// Transcribes recorded commands with configured cloud speech providers.
import { CloudProviderProfile } from '../../store/settingsStore';

const isTauri = typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window);

export type SttMode = 'auto' | 'local' | 'cloud';

export interface AudioTranscriptionResult {
  text: string | null;
  provider?: string;
  error?: string;
}

const WHISPER_PROMPT_RU = 'Русская речь.';
const WHISPER_PROMPT_EN = 'English speech.';

function normalizedMimeType(blob: Blob): string {
  // MediaRecorder may return parameters such as "codecs=opus". APIs expect the base MIME type.
  return (blob.type || 'audio/webm').split(';', 1)[0].trim().toLowerCase();
}

function audioExtension(mimeType: string): string {
  if (mimeType.includes('ogg')) return 'ogg';
  if (mimeType.includes('mp4')) return 'mp4';
  if (mimeType.includes('wav')) return 'wav';
  if (mimeType.includes('mpeg') || mimeType.includes('mp3')) return 'mp3';
  return 'webm';
}

function safeError(error: unknown, apiKey: string): string {
  const message = error instanceof Error ? error.message : String(error);
  const redacted = apiKey ? message.replaceAll(apiKey, '[redacted]') : message;
  return redacted.replace(/([?&]key=)[^&\s]+/gi, '$1[redacted]');
}

async function blobToBase64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let binary = '';
  // Avoid spreading a large byte array into a single call stack frame.
  const chunkSize = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + chunkSize));
  }
  return btoa(binary);
}

export async function transcribeAudioBlob(
  audioBlob: Blob,
  providers: CloudProviderProfile[] = [],
  language = 'ru',
  localModelConfigured = false,
  sttMode: SttMode = 'auto',
): Promise<AudioTranscriptionResult> {
  const failures: string[] = [];
  let localModelLoaded = false;

  const configuredCloud = providers.filter(
    (provider) => ['groq', 'gemini'].includes(provider.id) && provider.enabled && provider.apiKey?.trim(),
  );
  const dedicatedWhisper = [
    ...configuredCloud.filter((provider) => provider.id === 'groq'),
    ...configuredCloud.filter((provider) => provider.id === 'openai'),
  ];
  const orderedCloud = [
    ...dedicatedWhisper,
    ...configuredCloud.filter((provider) => provider.id === 'gemini'),
  ];

  // Automatic mode uses the local recognizer. Upload audio only in explicit cloud mode.
  const tryCloudFirst = sttMode === 'cloud';
  if (tryCloudFirst && orderedCloud.length > 0) {
    for (const provider of orderedCloud) {
      try {
        const text = provider.id === 'gemini'
          ? await transcribeViaGemini(audioBlob, provider, language)
          : await transcribeViaWhisperAPI(audioBlob, provider, provider.id === 'groq', language);
        if (text) return { text, provider: provider.name || provider.id };
        failures.push(`${provider.name || provider.id}: сервис вернул пустой текст`);
      } catch (error) {
        failures.push(`${provider.name || provider.id}: ${safeError(error, provider.apiKey.trim())}`);
      }
    }
    if (sttMode === 'cloud') {
      return { text: null, error: failures.join('; ') || 'Не удалось распознать аудио через облачный STT.' };
    }
  }

  // Use the native sherpa-rs engine when a model is loaded (either strictly in 'local' mode or fallback in 'auto' mode).
  if (isTauri && sttMode !== 'cloud') {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      if (await invoke<boolean>('voice_is_model_loaded')) {
        localModelLoaded = true;
        const samples = await decodeBlobToMono16k(audioBlob);
        const result = await invoke<{ clean_text?: string; is_hallucination?: boolean }>('voice_transcribe', {
          samples: Array.from(samples),
        });
        const text = result?.clean_text?.trim();
        if (text && !result.is_hallucination) return { text, provider: 'Локальная модель sherpa-rs' };
        failures.push('Локальная модель не выделила чистую речь из записи');
      }
    } catch (error) {
      failures.push(`Локальный STT: ${safeError(error, '')}`);
    }
  }

  // In explicit 'local' mode, NEVER upload audio to a cloud provider.
  if (sttMode === 'local' || sttMode === 'auto' || (tryCloudFirst && orderedCloud.length > 0)) {
    return {
      text: null,
      error: failures.join('; ') || (localModelLoaded
        ? 'Локальная модель не распознала речь. Повторите фразу или проверьте микрофон.'
        : localModelConfigured
          ? 'Локальная модель настроена, но не загружена. Облачная отправка записи отключена.'
          : 'Не удалось распознать речь.'),
    };
  }

  // Fallback to Gemini / cloud when no dedicated Whisper was tried earlier in 'auto' mode
  if (orderedCloud.length === 0) {
    return {
      text: null,
      error: [
        ...failures,
        'Не настроен STT API-ключ. Добавьте ключ Groq, OpenAI или Gemini в настройках провайдеров.',
      ].join('; '),
    };
  }

  for (const provider of orderedCloud) {
    try {
      const text = provider.id === 'gemini'
        ? await transcribeViaGemini(audioBlob, provider, language)
        : await transcribeViaWhisperAPI(audioBlob, provider, provider.id === 'groq', language);
      if (text) return { text, provider: provider.name || provider.id };
      failures.push(`${provider.name || provider.id}: сервис вернул пустой текст`);
    } catch (error) {
      failures.push(`${provider.name || provider.id}: ${safeError(error, provider.apiKey.trim())}`);
    }
  }

  return { text: null, error: failures.join('; ') || 'Не удалось распознать аудио.' };
}

async function decodeBlobToMono16k(blob: Blob): Promise<Float32Array> {
  const AudioContextClass = window.AudioContext
    || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AudioContextClass) throw new Error('Web Audio API недоступен для локальной транскрипции');

  const context = new AudioContextClass();
  try {
    const audio = await context.decodeAudioData(await blob.arrayBuffer());
    const channels = Array.from({ length: audio.numberOfChannels }, (_, i) => audio.getChannelData(i));
    const srcLen = audio.length;
    const srcRate = audio.sampleRate;
    const dstRate = 16000;

    // Mix down to mono first
    const monoSrc = new Float32Array(srcLen);
    if (channels.length === 1) {
      monoSrc.set(channels[0]);
    } else {
      for (let i = 0; i < srcLen; i++) {
        let sum = 0;
        for (const ch of channels) sum += ch[i] || 0;
        monoSrc[i] = sum / channels.length;
      }
    }

    if (srcRate === dstRate) return monoSrc;

    const targetLength = Math.max(1, Math.round(srcLen * dstRate / srcRate));
    const out = new Float32Array(targetLength);
    const ratio = srcRate / dstRate;

    if (ratio > 1) {
      // Anti-aliased box-averaging downsampling (much cleaner than point-sampled linear for 48kHz -> 16kHz)
      for (let i = 0; i < targetLength; i++) {
        const start = Math.floor(i * ratio);
        const end = Math.min(srcLen, Math.ceil((i + 1) * ratio));
        let sum = 0;
        let count = 0;
        for (let j = start; j < end; j++) {
          sum += monoSrc[j];
          count++;
        }
        out[i] = count > 0 ? sum / count : 0;
      }
    } else {
      for (let i = 0; i < targetLength; i++) {
        const pos = i * ratio;
        const left = Math.floor(pos);
        const frac = pos - left;
        const a = monoSrc[Math.min(left, srcLen - 1)] || 0;
        const b = monoSrc[Math.min(left + 1, srcLen - 1)] || 0;
        out[i] = a + (b - a) * frac;
      }
    }
    return out;
  } finally {
    await context.close().catch(() => {});
  }
}

async function transcribeViaGemini(
  audioBlob: Blob,
  provider: CloudProviderProfile,
  language: string,
): Promise<string | null> {
  const base64Audio = await blobToBase64(audioBlob);
  const model = provider.model?.trim() || 'gemini-3.6-flash';
  const cleanModel = model.startsWith('models/') ? model.slice(7) : model;
  const url = `https://generativelanguage.googleapis.com/v1beta/models/${cleanModel}:generateContent?key=${provider.apiKey.trim()}`;
  const langPrompt = language.startsWith('en')
    ? 'Transcribe exactly the spoken voice command in English. Return only the words that were spoken. Do not infer or complete a command.'
    : 'Точно расшифруй произнесённую голосовую команду на русском. Верни только услышанные слова. Не додумывай и не превращай фразу в другую команду.';
  const body = {
    contents: [{
      parts: [
        { text: langPrompt },
        { inline_data: { mime_type: normalizedMimeType(audioBlob), data: base64Audio } },
      ],
    }],
    generationConfig: { temperature: 0 },
  };

  let responseData: any;
  if (isTauri) {
    const { invoke } = await import('@tauri-apps/api/core');
    responseData = await invoke('jarvis_llm_request', {
      req: { url, headers: { 'Content-Type': 'application/json' }, body },
    });
  } else {
    const response = await fetch(url, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(30000),
    });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    responseData = await response.json();
  }

  const candidate = responseData?.candidates?.[0]?.content?.parts
    ?.map((part: { text?: string }) => part.text || '')
    .join(' ')
    .trim();
  return candidate || null;
}

async function transcribeViaWhisperAPI(
  audioBlob: Blob,
  provider: CloudProviderProfile,
  isGroq: boolean,
  language: string,
): Promise<string | null> {
  const url = isGroq
    ? 'https://api.groq.com/openai/v1/audio/transcriptions'
    : 'https://api.openai.com/v1/audio/transcriptions';
  const model = isGroq ? 'whisper-large-v3-turbo' : 'whisper-1';
  const mimeType = normalizedMimeType(audioBlob);
  const fileName = `audio.${audioExtension(mimeType)}`;
  const prompt = language.startsWith('en') ? WHISPER_PROMPT_EN : WHISPER_PROMPT_RU;

  if (isTauri) {
    const { invoke } = await import('@tauri-apps/api/core');
    const text = await invoke<string>('jarvis_whisper_transcribe', {
      req: {
        url,
        api_key: provider.apiKey.trim(),
        model,
        language,
        audio_base64: await blobToBase64(audioBlob),
        file_name: fileName,
        mime_type: mimeType,
        prompt,
      },
    });
    return text?.trim() || null;
  }

  const formData = new FormData();
  formData.append('file', audioBlob, fileName);
  formData.append('model', model);
  formData.append('language', language);
  formData.append('prompt', prompt);
  formData.append('temperature', '0');
  formData.append('response_format', 'json');
  const response = await fetch(url, {
    method: 'POST',
    headers: { Authorization: `Bearer ${provider.apiKey.trim()}` },
    body: formData,
    signal: AbortSignal.timeout(30000),
  });
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const data = (await response.json()) as { text?: string };
  return data.text?.trim() || null;
}
