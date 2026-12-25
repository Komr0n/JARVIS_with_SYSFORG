// src/lib/jarvis/voice-service.ts
// Гибридный голосовой сервис: Web Speech API + AudioRecorder (MediaRecorder + Web Audio RMS) + Whisper STT fallback

import { getJarvisTTS, getWakePhrase } from './jarvis-tts';
import { AudioRecorder } from './audio-recorder';
import { transcribeAudioBlob } from './whisper-stt';
import { CloudProviderProfile } from '../../store/settingsStore';

export type JarvisState = 'idle' | 'listening' | 'thinking' | 'executing' | 'speaking' | 'error';

export interface VoiceServiceConfig {
  language: string;          // 'ru-RU' | 'en-US'
  wakeWord: string;          // 'джарвис' | 'jarvis'
  continuousWakeWord: boolean;
  ttsEnabled: boolean;
  ttsVoice?: string;
  ttsRate: number;
  ttsPitch: number;
  sttEnabled: boolean;
  followUpListening?: boolean;
  followUpWindowMs?: number;
  sttMode?: 'auto' | 'local' | 'cloud';
  cloudProviders?: CloudProviderProfile[];
  localSttModel?: {
    encoderPath: string;
    decoderPath: string;
    tokensPath: string;
  };
}

type StateChangeListener = (state: JarvisState) => void;
type TranscriptListener = (text: string, isFinal: boolean) => void;
type CommandListener = (text: string) => void;
type ErrorListener = (message: string) => void;
type VolumeListener = (volume: number) => void;

interface ISpeechRecognitionEvent {
  results: {
    length: number;
    [index: number]: {
      isFinal: boolean;
      [index: number]: { transcript: string };
    };
  };
}

interface ISpeechRecognitionErrorEvent { error: string; }

interface ISpeechRecognition {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  maxAlternatives: number;
  start: () => void;
  stop: () => void;
  abort: () => void;
  onresult: ((event: ISpeechRecognitionEvent) => void) | null;
  onerror: ((event: ISpeechRecognitionErrorEvent) => void) | null;
  onend: (() => void) | null;
}

interface SpeechRecognitionConstructor { new (): ISpeechRecognition; }

const SpeechRecognitionClass: SpeechRecognitionConstructor | undefined =
  typeof window !== 'undefined'
    ? (window as unknown as { SpeechRecognition?: SpeechRecognitionConstructor }).SpeechRecognition ||
      (window as unknown as { webkitSpeechRecognition?: SpeechRecognitionConstructor }).webkitSpeechRecognition
    : undefined;

export const isSpeechRecognitionSupported = !!SpeechRecognitionClass;
export const isSpeechSynthesisSupported = typeof window !== 'undefined' && 'speechSynthesis' in window;

const COMMAND_WAIT_MS = 4500;
const SPEECH_END_MS = 2000;
const MAX_COMMAND_MS = 12000;
const WAKE_WORD_RESTART_DELAY = 300;
const MAX_WAKE_WORD_RESTARTS = 100; // Лимит рестартов за одну сессию wake word
const isTauriRuntime = typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

const PHANTOM_HALLUCINATIONS = [
  'спасибо за просмотр',
  'редактор субтитров',
  'субтитры',
  'продолжение следует',
  'подпишитесь на канал',
  'подпишитесь',
  'поставьте лайк',
  'thank you for watching',
  'subscribed',
  'please subscribe',
  'привет сири',
  'ok google',
  'hey google',
  'алиса',
  'маруся',
];

const BRACKET_EVENT_REGEX = /\[[^\]]*\]|\([^)]*\)|<\|[^|]*\|>|\[[^\]]*$|^\s*\([^)]*$/gi;
const TRUNCATED_EVENT_REGEX = /^[\[(]\s*(му|апло|смех|тиш|вздох|шум|music|applause|laughter|silence|noise|blank)/i;

/** Detects phrases and bracketed sound tokens (including truncated "[му") that STT hallucinates from silence/noise */
export function isAcousticHallucination(text: string): boolean {
  const raw = text.trim();
  if (!raw) return true;
  // Russian and English commands do not contain CJK ideographs.
  if (/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}]/u.test(raw)) return true;
  if (TRUNCATED_EVENT_REGEX.test(raw)) return true;
  const cleaned = raw.replace(BRACKET_EVENT_REGEX, ' ').replace(/\s+/g, ' ').trim();
  const lower = cleaned.toLowerCase();
  if (!lower || lower.replace(/[^\p{L}\p{N}]/gu, '').length < 3) return true;
  return PHANTOM_HALLUCINATIONS.some((p) => lower.includes(p));
}

export class VoiceService {
  private config: VoiceServiceConfig;
  private recognition: ISpeechRecognition | null = null;
  private audioRecorder = new AudioRecorder();

  private isWakeWordMode = false;
  private isCommandMode = false;
  private micPermissionGranted = false;
  private lastCapturedText = '';
  private _stopInProgress = false;

  private commandWaitTimer: ReturnType<typeof setTimeout> | null = null;
  private speechEndTimer: ReturnType<typeof setTimeout> | null = null;
  private followUpTimer: ReturnType<typeof setTimeout> | null = null;
  private maxCommandTimer: ReturnType<typeof setTimeout> | null = null;
  public isFollowUpWindow = false;
  private _pendingFollowUp = false;
  private followUpListeners: ((isFollowUp: boolean) => void)[] = [];
  private interimAccumulator = '';
  private wakeWordRestartCount = 0;
  private hasAudioSpeech = false;
  private lastSpeechTime = 0;
  private localSttModelSignature: string | null = null;
  private localSttModelLoadPromise: Promise<void> | null = null;
  private activeLocalModelName: string | null = null;
  private autoDiscoveryAttempted = false;
  private discoveredGiga: { encoderPath: string; decoderPath: string; tokensPath: string; modelName: string; modelType: string; modelPath: string } | null = null;

  private stateListeners: StateChangeListener[] = [];
  private transcriptListeners: TranscriptListener[] = [];
  private commandListeners: CommandListener[] = [];
  private errorListeners: ErrorListener[] = [];
  private volumeListeners: VolumeListener[] = [];

  private _state: JarvisState = 'idle';

  constructor(config: VoiceServiceConfig) {
    this.config = config;
  }

  get state(): JarvisState { return this._state; }

  updateConfig(config: Partial<VoiceServiceConfig>) {
    const previousMode = this.config.sttMode;
    this.config = { ...this.config, ...config };
    if (isTauriRuntime && previousMode !== 'cloud' && this.config.sttMode === 'cloud') {
      this.localSttModelSignature = null;
      void (this.localSttModelLoadPromise ?? Promise.resolve()).catch(() => {})
        .then(() => import('@tauri-apps/api/core'))
        .then(({ invoke }) => invoke('voice_unload_model'))
        .catch(() => {});
    }
    getJarvisTTS({
      ttsVoice: this.config.ttsVoice,
      ttsRate: this.config.ttsRate,
      ttsPitch: this.config.ttsPitch,
      ttsEnabled: this.config.ttsEnabled,
      language: this.config.language,
    });
  }

  private async resolveLocalModelPaths(): Promise<{
    encoderPath: string;
    decoderPath: string;
    tokensPath: string;
    modelName?: string;
    modelType?: string;
    modelPath?: string;
  } | null> {
    const configured = this.config.localSttModel;
    if (!isTauriRuntime) return null;
    if ((this.config.language || 'ru-RU').startsWith('ru') && this.discoveredGiga) return this.discoveredGiga;
    if (this.autoDiscoveryAttempted) return configured?.encoderPath && configured.decoderPath && configured.tokensPath ? configured : null;
    this.autoDiscoveryAttempted = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const giga = (this.config.language || 'ru-RU').startsWith('ru') ? await invoke<{
        tokens_path: string; model_name: string; model_path: string;
      } | null>('voice_find_giga_model') : null;
      if (giga) return this.discoveredGiga = {
        encoderPath: '', decoderPath: '', tokensPath: giga.tokens_path,
        modelName: giga.model_name, modelType: 'GigaAM', modelPath: giga.model_path,
      };
      if (configured?.encoderPath && configured.decoderPath && configured.tokensPath) return configured;
      const found = await invoke<{
        encoder_path: string;
        decoder_path: string;
        tokens_path: string;
        model_name: string;
      } | null>('voice_find_local_stt_model');
      if (found) {
        return {
          encoderPath: found.encoder_path,
          decoderPath: found.decoder_path,
          tokensPath: found.tokens_path,
          modelName: found.model_name,
        };
      }
    } catch (err) {
      console.warn('[VoiceService] Local STT auto-discovery failed:', err);
    }
    return null;
  }

  private async loadConfiguredLocalModel(): Promise<void> {
    if (!isTauriRuntime || this.config.sttMode === 'cloud') return;
    if (this.localSttModelLoadPromise) return this.localSttModelLoadPromise;

    const model = await this.resolveLocalModelPaths();
    if (!model) return;

    const lang = (this.config.language || 'ru-RU').split('-')[0];
    const signature = [model.modelPath, model.encoderPath, model.decoderPath, model.tokensPath, lang].join('|');
    if (signature === this.localSttModelSignature) {
      const { invoke } = await import('@tauri-apps/api/core');
      if (await invoke<boolean>('voice_is_model_loaded')) return;
    }
    this.localSttModelSignature = signature;

    this.localSttModelLoadPromise = import('@tauri-apps/api/core').then(({ invoke }) => invoke('voice_load_model', {
      config: model.modelType === 'GigaAM' ? {
        type: 'GigaAM', model: model.modelPath, tokens: model.tokensPath,
      } : {
        type: 'Whisper',
        encoder: model.encoderPath,
        decoder: model.decoderPath,
        tokens: model.tokensPath,
        language: lang,
      },
    })).then(() => {
      this.activeLocalModelName = model.modelName || model.encoderPath.split(/[\\/]/).pop() || 'Whisper';
      console.info('[VoiceService] Local STT model loaded:', this.activeLocalModelName);
    }).catch((error) => {
      this.localSttModelSignature = null;
      this.activeLocalModelName = null;
      console.error('[VoiceService] Local STT model could not be loaded:', error);
      this.notifyError(`Не удалось загрузить локальную STT-модель: ${String(error)}`);
      throw error;
    }).finally(() => {
      this.localSttModelLoadPromise = null;
    });
    return this.localSttModelLoadPromise;
  }

  getActiveLocalModelName(): string | null {
    return this.activeLocalModelName;
  }

  loadLocalSttModel(): Promise<void> {
    this.autoDiscoveryAttempted = false;
    this.localSttModelSignature = null;
    return this.loadConfiguredLocalModel();
  }

  // ─── Event listeners ────────────────────────────────────────────────────────

  onStateChange(listener: StateChangeListener) {
    this.stateListeners.push(listener);
    return () => { this.stateListeners = this.stateListeners.filter((l) => l !== listener); };
  }

  onTranscript(listener: TranscriptListener) {
    this.transcriptListeners.push(listener);
    return () => { this.transcriptListeners = this.transcriptListeners.filter((l) => l !== listener); };
  }

  onCommand(listener: CommandListener) {
    this.commandListeners.push(listener);
    return () => { this.commandListeners = this.commandListeners.filter((l) => l !== listener); };
  }

  onError(listener: ErrorListener) {
    this.errorListeners.push(listener);
    return () => { this.errorListeners = this.errorListeners.filter((l) => l !== listener); };
  }

  onFollowUpChange(listener: (isFollowUp: boolean) => void) {
    this.followUpListeners.push(listener);
    return () => { this.followUpListeners = this.followUpListeners.filter((l) => l !== listener); };
  }

  /** Set pending follow-up flag — prevents speak().onEnd from restarting wake word */
  setPendingFollowUp(pending: boolean) {
    this._pendingFollowUp = pending;
  }

    onVolume(listener: VolumeListener) {
    this.volumeListeners.push(listener);
    return () => { this.volumeListeners = this.volumeListeners.filter((l) => l !== listener); };
  }

  private setState(state: JarvisState) {
    this._state = state;
    if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
      import('@tauri-apps/api/core').then(({ invoke }) => {
        invoke('set_tray_icon', { active: state === 'listening' }).catch(() => {});
      }).catch(() => {});
    }
    this.stateListeners.forEach((l) => l(state));
  }

  private notifyError(msg: string) {
    this.errorListeners.forEach((l) => l(msg));
  }

  private notifyVolume(vol: number) {
    this.volumeListeners.forEach((l) => l(vol));
  }

  // ─── Разрешение микрофона ──────────────────────────────────────────────────

  async requestMicPermission(): Promise<boolean> {
    if (this.micPermissionGranted) return true;
    if (typeof navigator !== 'undefined' && navigator.mediaDevices?.getUserMedia) {
      try {
        const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
        stream.getTracks().forEach((t) => t.stop());
        this.micPermissionGranted = true;
        return true;
      } catch (err) {
        console.warn('[VoiceService] Mic permission failed:', err);
        this.notifyError('Доступ к микрофону заблокирован в системе. Разрешите доступ к микрофону.');
        return false;
      }
    }
    return true;
  }

  // ─── Wake Word Mode ─────────────────────────────────────────────────────────

  async startWakeWordListening() {
    if (!this.config.sttEnabled) return;

    if (!(await this.requestMicPermission())) return;

    this.stopAllTimers();
    this.destroyRecognition();
    // Не отменяем AudioRecorder при рестарте wake word — он не используется в этом режиме

    this.isWakeWordMode = true;
    this.isCommandMode = false;
    this.lastSpeechTime = 0;
    const recording = await this.audioRecorder.start({
      meterOnly: true,
      onVolume: (volume) => {
        if (this.audioRecorder.speechDetected && volume > 8) this.lastSpeechTime = Date.now();
      },
      onSpeechStart: () => { this.lastSpeechTime = Date.now(); },
    });
    if (!recording) {
      this.isWakeWordMode = false;
      this.notifyError('Не удалось открыть микрофон для голосовой активации.');
      return;
    }
    this.wakeWordRestartCount = 0;
    this.initRecognition(true /* continuous */);
    this.setState('idle');
  }

  private restartWakeWordRecognition() {
    if (!this.isWakeWordMode || !this.config.sttEnabled || !this.config.continuousWakeWord) return;
    this.destroyRecognition();
    this.initRecognition(true /* continuous */);
  }

  // ─── Manual Listen (кнопка 🎤) ──────────────────────────────────────────────

  async startFollowUpListening(windowMs?: number) {
    if (this.config.sttEnabled === false) return;
    if (this.config.followUpListening === false) return;

    // Ensure mic access before starting
    const permitted = await this.requestMicPermission();
    if (!permitted) {
      this._pendingFollowUp = false;
      this.setState('idle');
      return;
    }

    const duration = windowMs ?? this.config.followUpWindowMs ?? 4000;

    this.stopAllTimers();
    this.destroyRecognition();
    this.lastCapturedText = '';
    this.interimAccumulator = '';
    this.hasAudioSpeech = false;
    this.isWakeWordMode = false;
    this.isCommandMode = true;
    this.isFollowUpWindow = true;
    this._pendingFollowUp = false;
    this.setState('listening');
    this.followUpListeners.forEach((l) => l(true));

    this.followUpTimer = setTimeout(() => {
      if (this.isCommandMode && !this.hasAudioSpeech && !this.lastCapturedText && !this.interimAccumulator) {
        this.isFollowUpWindow = false;
        this.followUpListeners.forEach((l) => l(false));
        this.stopListening();
      }
    }, duration);

    const recordingStarted = await this.audioRecorder.start({
      onVolume: (vol) => this.notifyVolume(vol),
      onSpeechStart: () => {
        this.hasAudioSpeech = true;
        if (this.followUpTimer) {
          clearTimeout(this.followUpTimer);
          this.followUpTimer = null;
        }
        if (!this.maxCommandTimer) {
          this.maxCommandTimer = setTimeout(() => {
            if (this.isCommandMode) this.stopListening();
          }, MAX_COMMAND_MS);
        }
      },
      onSilence: () => {
        if (this.isCommandMode && (this.hasAudioSpeech || this.lastCapturedText || this.interimAccumulator)) {
          this.isFollowUpWindow = false;
          this.followUpListeners.forEach((l) => l(false));
          this.stopListening();
        }
      },
    });

    if (!recordingStarted) {
      this.isCommandMode = false;
      this.isFollowUpWindow = false;
      this.followUpListeners.forEach((l) => l(false));
      this.setState('idle');
      this.notifyError('Не удалось начать запись с микрофона. Проверьте разрешение и выбранное устройство ввода.');
      return;
    }

    if (isSpeechRecognitionSupported && !isTauriRuntime) {
      this.initRecognition(false);
    }
  }

    async startListening() {
    if (!this.config.sttEnabled) {
      this.notifyError('Голосовой ввод отключён в настройках.');
      return;
    }

    const permitted = await this.requestMicPermission();
    if (!permitted) {
      this.setState('error');
      setTimeout(() => this.setState('idle'), 2500);
      return;
    }

    this.stopAllTimers();
    this.audioRecorder.cancel();
    this.destroyRecognition();
    this.lastCapturedText = '';
    this.interimAccumulator = '';
    this.hasAudioSpeech = false;

    this.isWakeWordMode = false;
    this.isCommandMode = true;
    this.setState('listening');

    // Ensure local model load kicked off if available (non-blocking)
    void this.loadConfiguredLocalModel().catch(() => {});

    // 1. Запускаем AudioRecorder с анализатором громкости и VAD
    const recordingStarted = await this.audioRecorder.start({
      onVolume: (vol) => this.notifyVolume(vol),
      onSpeechStart: () => {
        this.hasAudioSpeech = true;
      },
      onSilence: () => {
        // При наступлении тишины после речи финализируем запись
        if (this.isCommandMode) {
          this.stopListening();
        }
      },
    });

    if (!recordingStarted) {
      this.isCommandMode = false;
      this.setState('error');
      this.notifyError('Не удалось начать запись с микрофона. Проверьте разрешение и выбранное устройство ввода.');
      setTimeout(() => this.setState('idle'), 2500);
      return;
    }

    // Максимальный таймаут записи, предотвращающий зависание в режиме слушания
    this.maxCommandTimer = setTimeout(() => {
      if (this.isCommandMode) {
        this.stopListening();
      }
    }, MAX_COMMAND_MS);

    // Browser builds can use Web Speech as a parallel recognizer. In Tauri,
    // finishing on Web Speech's first final result can truncate the audio blob
    // before native/cloud STT receives the complete command.
    if (isSpeechRecognitionSupported && !isTauriRuntime) {
      this.initRecognition(false);
    }
  }

  async stopListening() {
    // Guard: предотвращаем повторный вход (race condition между VAD, speechEndTimer и maxCommandTimer)
    if (this._stopInProgress) return;
    this._stopInProgress = true;

    this.stopAllTimers();
    this.destroyRecognition();
    this.notifyVolume(0);

    const wasCommandMode = this.isCommandMode;
    const wasFollowUp = this.isFollowUpWindow;
    this.isCommandMode = false;
    this.isWakeWordMode = false;
    if (this.isFollowUpWindow) {
      this.isFollowUpWindow = false;
      this.followUpListeners.forEach((l) => l(false));
    }

    // Останавливаем аудио-запись
    const speechDetected = this.hasAudioSpeech || this.audioRecorder.speechDetected;
    const audioBlob = await this.audioRecorder.stop();

    if (this._state === 'listening') {
      this.setState('idle');
    }

    if (wasCommandMode) {
      // Silence and background noise must never be sent to an ASR model.
      if (!speechDetected) {
        this._stopInProgress = false;
        this.setState('idle');
        if (!wasFollowUp) this.notifyError('Голос не обнаружен. Нажмите микрофон и произнесите команду.');
        if (this.config.continuousWakeWord) setTimeout(() => this.startWakeWordListening(), 400);
        return;
      }
      const captured = (this.lastCapturedText || this.interimAccumulator).trim();
      const hasCloudStt = this.config.cloudProviders?.some((provider) =>
        ['groq', 'openai', 'gemini'].includes(provider.id) && provider.enabled && provider.apiKey?.trim()
      ) ?? false;

      // Desktop commands must come from the recorded-audio STT. Web Speech can
      // hallucinate actionable commands from unrelated speech or background audio.
      if (audioBlob && audioBlob.size > 500) {
        this.setState('thinking');
        const lang = (this.config.language || 'ru-RU').split('-')[0];
        const model = this.config.localSttModel;
        const explicitLocalModel = Boolean(model?.encoderPath && model.decoderPath && model.tokensPath);
        await this.loadConfiguredLocalModel().catch(() => {});
        const transcription = await transcribeAudioBlob(
          audioBlob,
          this.config.cloudProviders,
          lang,
          explicitLocalModel,
          this.config.sttMode || 'auto',
        );
        this._stopInProgress = false;
        if (transcription.text && !isAcousticHallucination(transcription.text)) {
          this.onCommandReceived(transcription.text);
        } else if (!isTauriRuntime && captured) {
          // Browser builds can use their native browser recognizer as a fallback.
          this.onCommandReceived(captured);
        } else {
          this.setState('idle');
          if (!wasFollowUp) {
            this.notifyError(`Речь не распознана. ${transcription.error || 'Проверьте STT-провайдера и повторите команду.'}`);
          }
          if (this.config.continuousWakeWord) {
            setTimeout(() => this.startWakeWordListening(), 400);
          }
        }
      } else if (captured) {
        this._stopInProgress = false;
        if (!isTauriRuntime) {
          this.onCommandReceived(captured);
        } else {
          this.setState('idle');
          if (!wasFollowUp) {
            this.notifyError(hasCloudStt
              ? 'Запись слишком короткая для проверки. Удерживайте микрофон и повторите фразу.'
              : 'Для голосовых команд в приложении добавьте STT API-ключ Groq, OpenAI или Gemini в настройках.');
          }
        }
      } else {
        this._stopInProgress = false;
        this.setState('idle');
        if (!wasFollowUp) {
          this.notifyError('Голос не обнаружен. Нажмите микрофон и произнесите команду.');
        }
        if (this.config.continuousWakeWord) {
          setTimeout(() => this.startWakeWordListening(), 400);
        }
      }
    } else {
      this._stopInProgress = false;
    }
  }

  // ─── Internal Recognition ───────────────────────────────────────────────────

  private destroyRecognition() {
    if (this.recognition) {
      try { this.recognition.abort(); } catch { /* ok */ }
      this.recognition = null;
    }
  }

  private stopAllTimers() {
    if (this.commandWaitTimer) { clearTimeout(this.commandWaitTimer); this.commandWaitTimer = null; }
    if (this.speechEndTimer) { clearTimeout(this.speechEndTimer); this.speechEndTimer = null; }
    if (this.followUpTimer) { clearTimeout(this.followUpTimer); this.followUpTimer = null; }
    if (this.maxCommandTimer) { clearTimeout(this.maxCommandTimer); this.maxCommandTimer = null; }
  }

  private initRecognition(continuous: boolean) {
    if (!SpeechRecognitionClass) return;

    const rec = new SpeechRecognitionClass();
    rec.lang = this.config.language || 'ru-RU';
    rec.continuous = continuous;
    rec.interimResults = true;
    rec.maxAlternatives = 1;

    rec.onresult = (event: ISpeechRecognitionEvent) => {
      const result = event.results[event.results.length - 1];
      if (!result || !result[0]) return;
      const transcript = result[0].transcript.trim();
      const isFinal = result.isFinal;

      if (isAcousticHallucination(transcript)) {
        return;
      }

      if (this.isWakeWordMode && Date.now() - this.lastSpeechTime > 4000) return;
      if (this.isWakeWordMode || this.hasAudioSpeech) {
        this.transcriptListeners.forEach((l) => l(transcript, isFinal));
      }
      if (this.isCommandMode && !this.hasAudioSpeech) return;

      if (this.isWakeWordMode) {
        const lower = transcript.toLowerCase();
        const configured = (this.config.wakeWord || 'джарвис').toLowerCase();
        const wakeWords = [
          configured,
          'джарвис', 'жарвис', 'джарвиз', 'дарвис', 'jarvis', 'джарвес', 'чарвис',
        ];

        const match = wakeWords.find((w) => lower.includes(w));
        if (match) {
          const idx = lower.indexOf(match);
          const after = transcript.slice(idx + match.length).replace(/^[,:\s]+/, '').trim();

          if (after.length >= 3) {
            this.stopAllTimers();
            this.destroyRecognition();
            this.isWakeWordMode = false;
            this.onCommandReceived(after);
          } else {
            this.onWakeWordDetected();
          }
        }
      } else if (this.isCommandMode) {
        this.lastCapturedText = transcript;

        if (this.commandWaitTimer) {
          clearTimeout(this.commandWaitTimer);
          this.commandWaitTimer = null;
        }

        if (isFinal) {
          if (this.speechEndTimer) { clearTimeout(this.speechEndTimer); this.speechEndTimer = null; }
          const text = transcript.trim();
          if (text) {
            this.stopListening();
          }
        } else {
          this.interimAccumulator = transcript;
          // Сбрасываем таймер при каждом interim-результате — даём больше времени на речь
          if (this.speechEndTimer) clearTimeout(this.speechEndTimer);
          this.speechEndTimer = setTimeout(() => {
            if (this.isCommandMode) {
              // Если есть накопленный interim-текст, финализируем его как команду
              if (this.interimAccumulator || this.lastCapturedText) {
                this.stopListening();
              }
            }
          }, SPEECH_END_MS);
        }
      }
    };

    rec.onerror = (event: ISpeechRecognitionErrorEvent) => {
      const err = event.error;
      // Ошибки, которые безопасно игнорировать (no-speech, aborted, network при прерывании)
      const ignoredErrors = ['no-speech', 'aborted', 'network'];
      if (ignoredErrors.includes(err)) {
        if (this.isWakeWordMode) {
          this.wakeWordRestartCount++;
          if (this.wakeWordRestartCount < MAX_WAKE_WORD_RESTARTS) {
            // Прогрессивный backoff при частых рестартах
            const delay = Math.min(WAKE_WORD_RESTART_DELAY + this.wakeWordRestartCount * 50, 2000);
            setTimeout(() => {
              if (this.isWakeWordMode) this.restartWakeWordRecognition();
            }, delay);
          } else {
            console.warn('[VoiceService] Wake word restart limit reached, stopping.');
            this.isWakeWordMode = false;
            this.setState('idle');
          }
        }
        return;
      }

      console.warn('[VoiceService] Recognition error:', err);

      if (err === 'not-allowed') {
        this.notifyError('Доступ к микрофону заблокирован.');
      }

      // Не прерываем запись AudioRecorder при ошибке Web Speech API — AudioRecorder продолжит слушать!
      if (!this.audioRecorder.recording) {
        this.setState('error');
        setTimeout(() => {
          if (this._state === 'error') {
            this.setState('idle');
            if (this.isWakeWordMode && this.config.continuousWakeWord) {
              this.restartWakeWordRecognition();
            }
          }
        }, 2000);
      }
    };

    rec.onend = () => {
      if (this.isWakeWordMode) {
        // Web Speech API прервался — рестартуем (происходит часто на Windows WebView2)
        this.wakeWordRestartCount++;
        if (this.wakeWordRestartCount < MAX_WAKE_WORD_RESTARTS) {
          const delay = Math.min(WAKE_WORD_RESTART_DELAY + this.wakeWordRestartCount * 30, 1500);
          setTimeout(() => {
            if (this.isWakeWordMode) this.restartWakeWordRecognition();
          }, delay);
        }
      }
    };

    this.recognition = rec;
    try {
      rec.start();
    } catch (e) {
      console.warn('[VoiceService] Failed to start Web Speech recognition (using AudioRecorder):', e);
    }
  }

  private async onWakeWordDetected() {
    this.stopAllTimers();
    this.destroyRecognition();
    this.audioRecorder.cancel();
    this.isWakeWordMode = false;

    const phrase = getWakePhrase(this.config.language);
    this.setState('speaking');

    const tts = getJarvisTTS({
      ttsVoice: this.config.ttsVoice,
      ttsRate: this.config.ttsRate,
      ttsPitch: this.config.ttsPitch,
      ttsEnabled: this.config.ttsEnabled,
      language: this.config.language,
    });

    await tts.speak(phrase, { quick: true });

    // Слушаем команду
    await this.startListening();

    this.commandWaitTimer = setTimeout(() => {
      if (this.isCommandMode && !this.lastCapturedText && !this.interimAccumulator) {
        this.stopListening();
      }
    }, COMMAND_WAIT_MS);
  }

  private onCommandReceived(text: string) {
    if (isAcousticHallucination(text)) {
      console.warn('[VoiceService] Discarding acoustic hallucination in onCommandReceived:', text);
      this.stopAllTimers();
      this.destroyRecognition();
      this.isCommandMode = false;
      this.setState('idle');
      return;
    }

    this.stopAllTimers();
    this.destroyRecognition();
    this.audioRecorder.cancel();
    this.isCommandMode = false;
    if (this.isFollowUpWindow) {
      this.isFollowUpWindow = false;
      this.followUpListeners.forEach((l) => l(false));
    }
    this.interimAccumulator = '';
    this.lastCapturedText = '';
    this.commandListeners.forEach((l) => l(text));
  }

  // ─── TTS ────────────────────────────────────────────────────────────────────

  speak(text: string, opts: { quick?: boolean } = {}): Promise<void> {
    const tts = getJarvisTTS({
      ttsVoice: this.config.ttsVoice,
      ttsRate: this.config.ttsRate,
      ttsPitch: this.config.ttsPitch,
      ttsEnabled: this.config.ttsEnabled,
      language: this.config.language,
    });

    if (!opts.quick) this.setState('speaking');

    return tts.speak(text, {
      quick: opts.quick,
      onEnd: () => {
        if (!opts.quick) this.setState('idle');
        // Don't restart wake word if follow-up listening is pending
        if (!this._pendingFollowUp && this.config.continuousWakeWord) {
          setTimeout(() => this.startWakeWordListening(), 400);
        }
      },
    });
  }

  stopSpeaking() {
    getJarvisTTS().stop();
    if (this._state === 'speaking') this.setState('idle');
  }

  getAvailableVoices(): SpeechSynthesisVoice[] {
    return window.speechSynthesis?.getVoices() ?? [];
  }

  destroy() {
    this.stopAllTimers();
    this.destroyRecognition();
    this.audioRecorder.cancel();
    getJarvisTTS().stop();
    this.stateListeners = [];
    this.transcriptListeners = [];
    this.commandListeners = [];
    this.errorListeners = [];
    this.volumeListeners = [];
  }
}

// ─── Синглтон ─────────────────────────────────────────────────────────────────

let _voiceService: VoiceService | null = null;

export function getVoiceService(config?: Partial<VoiceServiceConfig>): VoiceService {
  if (!_voiceService) {
    _voiceService = new VoiceService({
      language: 'ru-RU',
      wakeWord: 'джарвис',
      continuousWakeWord: false,
      ttsEnabled: true,
      ttsRate: 1.0,
      ttsPitch: 1.0,
      sttEnabled: true,
      ...config,
    });
  } else if (config) {
    _voiceService.updateConfig(config);
  }
  return _voiceService;
}
