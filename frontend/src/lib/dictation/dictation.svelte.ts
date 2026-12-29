// Speech to words for a text box: record, have the engine read it, hand the words over. Nothing is sent to the
// assistant here. The engine deletes the sound once it is read (Scarlet apps/server/src/routes/notes.ts, `/speech`).
import { ScarletApiError } from '@scarlet/shared';
import { engine, engineError } from '#lib/engine/client.js';
import { recordingProblem, startProblem, type MicrophoneProblem } from './microphone';
import { Recorder } from './recorder.svelte';

/** After this long the page says why it may take a while. */
const SLOW_MS = 8_000;

export class Dictation {
  readonly recorder = new Recorder();
  problem = $state.raw<MicrophoneProblem | null>(null);
  /** The recording whose reading failed, to try again without saying it again. */
  failed = $state.raw<Blob | null>(null);
  slow = $state(false);
  #reading = $state.raw<AbortController | null>(null);

  readonly state = $derived.by(() =>
    this.recorder.state !== 'idle' ? this.recorder.state : this.#reading ? 'reading' : 'idle'
  );

  constructor(private readonly deliver: (words: string) => void) {}

  async start(): Promise<void> {
    if (this.state !== 'idle') return;
    this.failed = null;
    this.problem = recordingProblem();
    if (this.problem) return;
    // Loads the model while the user speaks. Without it the reading only takes longer.
    void engine.warmSpeech().catch(() => undefined);
    let sound: Blob | null;
    try {
      sound = await this.recorder.record();
    } catch (e) {
      this.problem = startProblem(e);
      return;
    }
    if (sound) await this.#read(sound);
  }

  /** Ends the recording; its words follow. */
  stop(): void {
    this.recorder.stop();
  }

  /** Throws away the recording, or its words when they are on their way. */
  discard(): void {
    this.recorder.stop(true);
    this.#reading?.abort();
    this.#reading = null;
    this.failed = null;
  }

  async retry(): Promise<void> {
    if (this.failed && this.state === 'idle') await this.#read(this.failed);
  }

  async #read(sound: Blob): Promise<void> {
    const reading = new AbortController();
    this.#reading = reading;
    this.failed = null;
    this.problem = null;
    this.slow = false;
    const timer = setTimeout(() => (this.slow = this.#reading === reading), SLOW_MS);
    try {
      const { text } = await engine.speechToText(sound, { signal: reading.signal });
      if (!reading.signal.aborted) this.deliver(text.trim());
    } catch (e) {
      if (reading.signal.aborted) return;
      this.problem = { message: engineError(e), help: false };
      // The same silence would be heard again.
      if (!(e instanceof ScarletApiError && e.code === 'no_speech')) this.failed = sound;
    } finally {
      clearTimeout(timer);
      if (this.#reading === reading) this.#reading = null;
    }
  }
}
