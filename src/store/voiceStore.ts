import { create } from 'zustand';
import { invoke } from '@tauri-apps/api/core';

export type TtsEngineType = 'piper' | 'kokoro' | 'cloned' | 'browser' | 'auto';

export interface BackendComparisonItem {
  name: string;
  recommended: boolean;
  license: string;
  ru_quality: string;
  en_quality: string;
  rtf_cuda: number;
  vram_mb: number;
  min_reference_sec: number;
  architecture: string;
  notes: string;
}

export interface VoiceCloneComparison {
  hardware_target: string;
  backends: BackendComparisonItem[];
}

export interface SidecarHardwareInfo {
  python_version: string;
  cuda_available: boolean;
  device_name: string;
  vram_total_mb: number;
  vram_free_mb: number;
  backends: string[];
}

export interface VoiceEnrollmentResult {
  status: string;
  enrolled_path?: string;
  duration_sec?: number;
  sample_rate?: number;
  quality_score?: number;
  message: string;
}

export interface TtsAudioResult {
  samples: number[];
  sample_rate: number;
  duration_sec: number;
  wav_base64: string;
  engine_used: string;
  language: string;
}

interface VoiceState {
  selectedEngine: TtsEngineType;
  language: 'ru' | 'en';
  speed: number;
  isSpeaking: boolean;
  bargeInEnabled: boolean;
  bargeInCount: number;
  lastSpokenText: string;
  enrolledVoice: {
    enrolled: boolean;
    path: string;
    durationSec: number;
    qualityScore: number;
  } | null;
  sidecarStatus: SidecarHardwareInfo | null;
  comparisonMatrix: VoiceCloneComparison | null;
  isModalOpen: boolean;
  activeTab: 'settings' | 'enrollment' | 'benchmark';
  isLoading: boolean;
  statusMessage: string | null;

  // Actions
  setSelectedEngine: (engine: TtsEngineType) => void;
  setLanguage: (lang: 'ru' | 'en') => void;
  setSpeed: (speed: number) => void;
  setBargeInEnabled: (enabled: boolean) => Promise<void>;
  setModalOpen: (open: boolean) => void;
  setActiveTab: (tab: 'settings' | 'enrollment' | 'benchmark') => void;
  speak: (text: string) => Promise<void>;
  stopSpeaking: () => Promise<void>;
  enrollVoice: (audioPath: string, consentGiven: boolean) => Promise<VoiceEnrollmentResult>;
  fetchSidecarStatus: () => Promise<void>;
  fetchComparisonMatrix: () => Promise<void>;
  shutdownSidecar: () => Promise<void>;
}

export const useVoiceStore = create<VoiceState>((set, get) => ({
  selectedEngine: 'auto',
  language: 'ru',
  speed: 1.0,
  isSpeaking: false,
  bargeInEnabled: true,
  bargeInCount: 0,
  lastSpokenText: '',
  enrolledVoice: null,
  sidecarStatus: null,
  comparisonMatrix: null,
  isModalOpen: false,
  activeTab: 'settings',
  isLoading: false,
  statusMessage: null,

  setSelectedEngine: (engine) => set({ selectedEngine: engine }),
  setLanguage: (language) => set({ language }),
  setSpeed: (speed) => set({ speed }),
  setModalOpen: (isModalOpen) => set({ isModalOpen }),
  setActiveTab: (activeTab) => set({ activeTab }),

  setBargeInEnabled: async (enabled) => {
    try {
      await invoke('voice_barge_in_set_enabled', { enabled });
      set({ bargeInEnabled: enabled });
    } catch {
      set({ bargeInEnabled: enabled });
    }
  },

  speak: async (text: string) => {
    if (!text.trim()) return;
    const { selectedEngine, language, speed } = get();

    set({ isSpeaking: true, lastSpokenText: text, statusMessage: 'Синтез речи...' });

    // Fallback to browser SpeechSynthesis if selected
    if (selectedEngine === 'browser') {
      try {
        if ('speechSynthesis' in window) {
          window.speechSynthesis.cancel();
          const utterance = new SpeechSynthesisUtterance(text);
          utterance.lang = language === 'ru' ? 'ru-RU' : 'en-US';
          utterance.rate = speed;
          utterance.onend = () => set({ isSpeaking: false, statusMessage: null });
          utterance.onerror = () => set({ isSpeaking: false, statusMessage: null });
          window.speechSynthesis.speak(utterance);
          return;
        }
      } catch (err) {
        console.warn('Browser TTS failed, falling back to native engine:', err);
      }
    }

    try {
      let audioRes: TtsAudioResult;

      if (selectedEngine === 'cloned') {
        audioRes = await invoke<TtsAudioResult>('voice_clone_synthesize', {
          text,
          language,
          backend: 'f5-tts',
          speed,
        });
      } else {
        const engineMap: Record<string, string> = {
          piper: 'piper',
          kokoro: 'kokoro',
          auto: 'auto',
        };
        audioRes = await invoke<TtsAudioResult>('voice_tts_synthesize', {
          request: {
            text,
            engine: engineMap[selectedEngine] || 'auto',
            language,
            speaker_id: 0,
            speed,
          },
        });
      }

      set({ statusMessage: `Воспроизведение (${audioRes.engine_used})...` });

      // Play synthesized audio via native CPAL output
      await invoke('voice_tts_play_wav', { wavBase64: audioRes.wav_base64 });

      // Also support HTML5 Audio in WebView as backup
      const audio = new Audio(`data:audio/wav;base64,${audioRes.wav_base64}`);
      audio.onended = () => {
        set({ isSpeaking: false, statusMessage: null });
      };
      audio.play().catch(() => {
        // Ignored if browser blocks autoplay or native played it
      });

      // Clear speaking flag after duration
      setTimeout(() => {
        set({ isSpeaking: false, statusMessage: null });
      }, Math.max(1000, audioRes.duration_sec * 1000));
    } catch (err: any) {
      console.error('Speech synthesis error:', err);
      set({
        isSpeaking: false,
        statusMessage: `Ошибка синтеза: ${err?.message || String(err)}`,
      });
      setTimeout(() => set({ statusMessage: null }), 4000);
    }
  },

  stopSpeaking: async () => {
    try {
      await invoke('voice_tts_stop');
    } catch (e) {
      console.warn('Failed to stop native voice:', e);
    }
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
    set({
      isSpeaking: false,
      bargeInCount: get().bargeInCount + 1,
      statusMessage: 'Речь прервана (barge-in)',
    });
    setTimeout(() => set({ statusMessage: null }), 2000);
  },

  enrollVoice: async (audioPath: string, consentGiven: boolean) => {
    set({ isLoading: true, statusMessage: 'Регистрация эталона голоса...' });
    try {
      const res = await invoke<VoiceEnrollmentResult>('voice_clone_enroll', {
        audioPath,
        consentGiven,
      });
      if (res.status === 'ok') {
        set({
          enrolledVoice: {
            enrolled: true,
            path: res.enrolled_path || audioPath,
            durationSec: res.duration_sec || 10,
            qualityScore: res.quality_score || 0.95,
          },
          statusMessage: 'Голос успешно зарегистрирован!',
        });
      } else {
        set({ statusMessage: res.message });
      }
      return res;
    } catch (err: any) {
      const msg = err?.message || String(err);
      set({ statusMessage: `Ошибка регистрации: ${msg}` });
      return { status: 'error', message: msg };
    } finally {
      set({ isLoading: false });
    }
  },

  fetchSidecarStatus: async () => {
    try {
      const status = await invoke<SidecarHardwareInfo>('voice_clone_sidecar_status');
      set({ sidecarStatus: status });
    } catch (err) {
      console.warn('Sidecar not yet started:', err);
    }
  },

  fetchComparisonMatrix: async () => {
    try {
      const matrix = await invoke<VoiceCloneComparison>('voice_clone_compare_backends');
      set({ comparisonMatrix: matrix });
    } catch (err) {
      console.warn('Failed to fetch voice clone comparison:', err);
    }
  },

  shutdownSidecar: async () => {
    try {
      await invoke('voice_clone_sidecar_shutdown');
      set({ sidecarStatus: null, statusMessage: 'Python sidecar выгружен из памяти.' });
      setTimeout(() => set({ statusMessage: null }), 3000);
    } catch (err) {
      console.error('Failed to shutdown sidecar:', err);
    }
  },
}));
