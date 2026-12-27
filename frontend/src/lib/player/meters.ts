// Peak and RMS of what a media element plays, read with Web Audio.
// https://developer.mozilla.org/en-US/docs/Web/API/AnalyserNode/getFloatTimeDomainData
// https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/createMediaElementSource
// https://developer.mozilla.org/en-US/docs/Web/API/ChannelSplitterNode
//
// Once an element has a source node, its sound reaches the speakers only through the audio context, and it can never
// have a second one. So the node is made once, kept for the element's life and always wired to the speakers; the
// meters are a side branch that can come and go. It is made only when the context is running: a suspended context
// would leave the player silent.

export interface Level {
  /** Linear, 1 is full scale. */
  peak: number;
  rms: number;
}

export const dbfs = (linear: number): number => 20 * Math.log10(linear);

export function levels(samples: Float32Array): Level {
  let peak = 0;
  let squares = 0;
  for (const sample of samples) {
    peak = Math.max(peak, Math.abs(sample));
    squares += sample * sample;
  }
  return { peak, rms: Math.sqrt(squares / samples.length) };
}

/** 43 ms at 48 kHz: longer than a screen frame, so no peak falls between two reads. */
const FFT_SIZE = 2048;
const CHANNELS = 2;

const meters = new WeakMap<HTMLMediaElement, Meter>();
let shared: AudioContext | undefined;

export class Meter {
  readonly #context: AudioContext;
  readonly #source: MediaElementAudioSourceNode;
  /** A mono source is upmixed to both sides: a splitter alone would leave the right one silent. */
  readonly #stereo: GainNode;
  readonly #analysers: AnalyserNode[];
  readonly #samples = new Float32Array(FFT_SIZE);
  #listening = false;

  private constructor(media: HTMLMediaElement, context: AudioContext) {
    this.#context = context;
    this.#source = context.createMediaElementSource(media);
    this.#source.connect(context.destination);
    this.#stereo = context.createGain();
    this.#stereo.channelCount = CHANNELS;
    this.#stereo.channelCountMode = 'explicit';
    const splitter = context.createChannelSplitter(CHANNELS);
    this.#stereo.connect(splitter);
    this.#analysers = Array.from({ length: CHANNELS }, (_, channel) => {
      const analyser = context.createAnalyser();
      analyser.fftSize = FFT_SIZE;
      splitter.connect(analyser, channel);
      return analyser;
    });
  }

  /**
   * The element's meter, or null while the browser will not run an audio context (no click or key press yet). Call it
   * from a user gesture or the element's `play` event.
   */
  static async for(media: HTMLMediaElement, context?: AudioContext): Promise<Meter | null> {
    const audio = context ?? (shared ??= new AudioContext());
    // A blocked resume stays pending until the next gesture, and is asked again then.
    await audio.resume();
    if (audio.state !== 'running') return null;
    let meter = meters.get(media);
    if (!meter) meters.set(media, (meter = new Meter(media, audio)));
    return meter;
  }

  /** The browser may put the context to sleep, and the element's sound with it: wake it when playback starts. */
  wake(): void {
    void this.#context.resume();
  }

  listen(): void {
    if (this.#listening) return;
    this.#source.connect(this.#stereo);
    this.#listening = true;
  }

  /** Take the meters off; the sound stays on. */
  stop(): void {
    if (!this.#listening) return;
    this.#source.disconnect(this.#stereo);
    this.#listening = false;
  }

  /** Left and right over the last moment. */
  read(): Level[] {
    return this.#analysers.map((analyser) => {
      analyser.getFloatTimeDomainData(this.#samples);
      return levels(this.#samples);
    });
  }
}
