// src/lib/jarvis/audio-recorder.ts
// Запись аудио с микрофона + анализатор громкости (AudioContext) + VAD (детектор тишины)

export interface AudioRecorderEvents {
  meterOnly?: boolean;
  onVolume?: (volume: number) => void; // 0..100
  onSpeechStart?: () => void;
  onSilence?: () => void;
}

export class AudioRecorder {
  private mediaStream: MediaStream | null = null;
  private mediaRecorder: MediaRecorder | null = null;
  private audioCtx: AudioContext | null = null;
  private analyser: AnalyserNode | null = null;
  private chunks: Blob[] = [];
  private meterIntervalId: ReturnType<typeof setInterval> | null = null;
  private silenceTimer: ReturnType<typeof setTimeout> | null = null;
  private isRecording = false;
  private hasUserSpoken = false;

  get recording(): boolean {
    return this.isRecording;
  }

  get speechDetected(): boolean {
    return this.hasUserSpoken;
  }

  async start(events: AudioRecorderEvents = {}): Promise<boolean> {
    if (this.isRecording) return true;

    try {
      this.mediaStream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      });
    } catch (err) {
      console.warn('[AudioRecorder] getUserMedia error:', err);
      return false;
    }

    this.chunks = [];
    this.isRecording = true;
    this.hasUserSpoken = false;

    // 1. MediaRecorder
    if (!events.meterOnly) try {
      const supportedMimeType = [
        'audio/webm;codecs=opus',
        'audio/webm',
        'audio/ogg;codecs=opus',
        'audio/ogg',
        'audio/mp4',
      ].find((type) => MediaRecorder.isTypeSupported(type));

      this.mediaRecorder = supportedMimeType
        ? new MediaRecorder(this.mediaStream, { mimeType: supportedMimeType })
        : new MediaRecorder(this.mediaStream);
      this.mediaRecorder.ondataavailable = (e) => {
        if (e.data.size > 0) this.chunks.push(e.data);
      };
      this.mediaRecorder.start(100);
    } catch (e) {
      console.warn('[AudioRecorder] MediaRecorder init failed:', e);
    }

    // 2. AudioContext + Analyser для визуализации громкости и VAD
    try {
      const AudioCtxClass = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      this.audioCtx = new AudioCtxClass();
      if (this.audioCtx.state === 'suspended') {
        this.audioCtx.resume().catch(() => {});
      }
      const source = this.audioCtx.createMediaStreamSource(this.mediaStream);
      this.analyser = this.audioCtx.createAnalyser();
      this.analyser.fftSize = 1024;
      this.analyser.smoothingTimeConstant = 0;
      source.connect(this.analyser);

      const dataArray = new Float32Array(this.analyser.fftSize);
      let speechFrames = 0;

      const updateMeter = () => {
        if (!this.isRecording || !this.analyser) return;

        if (this.audioCtx && this.audioCtx.state === 'suspended') {
          this.audioCtx.resume().catch(() => {});
        }

        // Time-domain RMS tracks quiet speech more reliably than averaging FFT bins.
        this.analyser.getFloatTimeDomainData(dataArray);
        let sumSquares = 0;
        for (let i = 0; i < dataArray.length; i++) sumSquares += dataArray[i] * dataArray[i];
        const rms = Math.sqrt(sumSquares / dataArray.length);
        const volume = Math.min(100, Math.round(rms * 500));

        events.onVolume?.(volume);

        // Require 4 consecutive frames (~200ms) above noise floor so clicks/breathing/echo tails do not trigger VAD.
        if (rms > 0.015) {
          speechFrames++;
          if (speechFrames >= 4 && !this.hasUserSpoken) {
            this.hasUserSpoken = true;
            events.onSpeechStart?.();
          }
          if (this.silenceTimer) {
            clearTimeout(this.silenceTimer);
            this.silenceTimer = null;
          }
        } else {
          speechFrames = 0;
          if (!this.hasUserSpoken || this.silenceTimer) {
            return;
          }
          // Тишина ПОСЛЕ того как пользователь заговорил — финализируем через 1.3 сек
          this.silenceTimer = setTimeout(() => {
            if (this.isRecording) {
              events.onSilence?.();
            }
          }, 1300);
        }
      };

      // Use setInterval instead of requestAnimationFrame so VAD keeps working in background tabs/windows
      this.meterIntervalId = setInterval(updateMeter, 50);
      updateMeter();
    } catch (e) {
      console.warn('[AudioRecorder] AudioContext meter failed:', e);
    }

    return true;
  }

  async stop(): Promise<Blob | null> {
    if (!this.isRecording) return null;
    this.isRecording = false;

    if (this.meterIntervalId) {
      clearInterval(this.meterIntervalId);
      this.meterIntervalId = null;
    }
    if (this.silenceTimer) {
      clearTimeout(this.silenceTimer);
      this.silenceTimer = null;
    }

    return new Promise((resolve) => {
      if (this.mediaRecorder && this.mediaRecorder.state !== 'inactive') {
        this.mediaRecorder.onstop = () => {
          const blob = new Blob(this.chunks, { type: this.mediaRecorder?.mimeType || 'audio/webm' });
          this.cleanup();
          resolve(blob);
        };
        try {
          this.mediaRecorder.stop();
        } catch {
          this.cleanup();
          resolve(null);
        }
      } else {
        this.cleanup();
        resolve(null);
      }
    });
  }

  cancel() {
    this.isRecording = false;
    if (this.meterIntervalId) {
      clearInterval(this.meterIntervalId);
      this.meterIntervalId = null;
    }
    if (this.silenceTimer) {
      clearTimeout(this.silenceTimer);
      this.silenceTimer = null;
    }
    try {
      if (this.mediaRecorder && this.mediaRecorder.state !== 'inactive') {
        this.mediaRecorder.stop();
      }
    } catch { /* ok */ }
    this.cleanup();
  }

  private cleanup() {
    if (this.mediaStream) {
      this.mediaStream.getTracks().forEach((t) => t.stop());
      this.mediaStream = null;
    }
    if (this.audioCtx && this.audioCtx.state !== 'closed') {
      try { this.audioCtx.close(); } catch { /* ok */ }
      this.audioCtx = null;
    }
    this.analyser = null;
    this.mediaRecorder = null;
    this.chunks = [];
  }
}
