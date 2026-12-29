// The microphone, one recording at a time. The behaviour follows Scarlet's `useRecorder` (MIT, Copyright (c) 2026
// Matthew Berman and Scarlet contributors), apps/web/src/lib/recorder.ts at v0.1.1666.
import { voiceLevel } from './voiceLevel';

/** The longest recording; it then ends as if Stop was pressed. */
const MAX_SECONDS = 300;
/** Shorter than this holds no word: a slip of the finger. */
const MIN_SECONDS = 0.4;
/** The longest wait for the microphone's first sound before it counts as listening anyway. */
const READY_SECONDS = 1.5;
const TICK_MS = 80;
/** Plenty for speech; browsers otherwise take up to four times as much. */
const BITS_PER_SECOND = 32_000;

interface Take {
  ended: boolean;
  discarded: boolean;
  recorder?: MediaRecorder;
}

/** Reads the loudness of `stream`; null where Web Audio does not work, and then there is no meter. */
function openMeter(stream: MediaStream): { read(): Float32Array; close(): void } | null {
  try {
    const audio = new AudioContext();
    const analyser = audio.createAnalyser();
    analyser.fftSize = 1024;
    audio.createMediaStreamSource(stream).connect(analyser);
    void audio.resume().catch(() => undefined);
    const samples = new Float32Array(analyser.fftSize);
    return {
      read() {
        analyser.getFloatTimeDomainData(samples);
        return samples;
      },
      close: () => void audio.close().catch(() => undefined),
    };
  } catch {
    return null;
  }
}

export class Recorder {
  /** `opening` until the microphone sends real sound: a Bluetooth one is silent at first, and words said then are lost. */
  state = $state<'idle' | 'opening' | 'recording'>('idle');
  seconds = $state(0);
  /** 0 to 1. */
  level = $state(0);
  #take: Take | null = null;

  /** Records until `stop`. Null when it was discarded or held nothing. Rejects when the microphone fails. */
  async record(): Promise<Blob | null> {
    if (this.#take) return null;
    const take: Take = { ended: false, discarded: false };
    this.#take = take;
    this.state = 'opening';
    let stream: MediaStream | undefined;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
      });
      // Stopped while the browser was still asking.
      if (take.ended) return null;
      return await this.#capture(take, stream);
    } catch (e) {
      if (take.discarded || (take.ended && !take.recorder)) return null;
      throw e;
    } finally {
      stream?.getTracks().forEach((track) => track.stop());
      this.#release(take);
    }
  }

  /** Ends the recording and keeps it; `discard` throws it away. */
  stop(discard = false): void {
    const take = this.#take;
    if (!take) return;
    take.ended = true;
    take.discarded ||= discard;
    if (!take.recorder) this.#release(take);
    else if (take.recorder.state !== 'inactive') take.recorder.stop();
  }

  #release(take: Take): void {
    if (this.#take !== take) return;
    this.#take = null;
    this.state = 'idle';
    this.seconds = 0;
    this.level = 0;
  }

  async #capture(take: Take, stream: MediaStream): Promise<Blob | null> {
    const recorder = new MediaRecorder(stream, { audioBitsPerSecond: BITS_PER_SECOND });
    take.recorder = recorder;
    const parts: Blob[] = [];
    recorder.ondataavailable = (e) => void (e.data.size && parts.push(e.data));
    const stopped = new Promise<void>((resolve, reject) => {
      // Also when the microphone is unplugged: what was said until then counts.
      recorder.onstop = () => resolve();
      recorder.onerror = () => reject(new Error('recording failed'));
    });
    recorder.start(1000);
    const began = performance.now();
    const elapsed = () => (performance.now() - began) / 1000;
    const meter = openMeter(stream);
    const tick = () => {
      const samples = meter?.read();
      if (samples) this.level = voiceLevel(samples);
      this.seconds = elapsed();
      if (!samples || samples.some((v) => v !== 0) || this.seconds >= READY_SECONDS) {
        this.state = 'recording';
      }
      if (this.seconds >= MAX_SECONDS) this.stop();
    };
    const timer = setInterval(tick, TICK_MS);
    try {
      await stopped;
    } finally {
      clearInterval(timer);
      meter?.close();
    }
    if (take.discarded || elapsed() < MIN_SECONDS || !parts.length) return null;
    return new Blob(parts, { type: recorder.mimeType });
  }
}
