// Waveform peaks from the engine: few requests at a time, each tile once, a bounded memory of them.
import type { ScarletClient } from '@scarlet/shared';

export interface WaveRequest {
  mediaId: string;
  /** Source seconds. */
  from: number;
  to: number;
  points: number;
  audioTrack?: number | 'all';
}

export type FetchPeaks = (request: WaveRequest) => Promise<{ peaks: number[] }>;

export class WaveformLoader {
  #cache = new Map<string, Promise<number[]>>();
  #waiting: (() => void)[] = [];
  #running = 0;

  constructor(
    private readonly fetch: FetchPeaks,
    private readonly concurrency = 4,
    private readonly capacity = 300
  ) {}

  load(request: WaveRequest): Promise<number[]> {
    const { mediaId, from, to, points, audioTrack } = request;
    const key = [mediaId, audioTrack ?? '', from, to, points].join(':');
    const known = this.#cache.get(key);
    if (known) {
      // Re-inserting keeps the map in order of last use.
      this.#cache.delete(key);
      this.#cache.set(key, known);
      return known;
    }
    const result = this.#queued(request);
    this.#cache.set(key, result);
    // A failure (peaks not prepared yet) is not remembered.
    result.catch(() => this.#cache.delete(key));
    while (this.#cache.size > this.capacity) {
      this.#cache.delete(this.#cache.keys().next().value!);
    }
    return result;
  }

  async #queued(request: WaveRequest): Promise<number[]> {
    // A finished request hands its place to the next in line, so the count does not change.
    if (this.#running < this.concurrency) this.#running++;
    else await new Promise<void>((resolve) => this.#waiting.push(resolve));
    try {
      return (await this.fetch(request)).peaks;
    } finally {
      const next = this.#waiting.shift();
      if (next) next();
      else this.#running--;
    }
  }
}

export function engineWaveforms(engine: Pick<ScarletClient, 'waveform'>): WaveformLoader {
  return new WaveformLoader(({ mediaId, from, to, points, audioTrack }) =>
    engine.waveform(mediaId, from, to, points, false, false, { audioTrack })
  );
}
