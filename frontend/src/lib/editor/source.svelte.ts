// The source monitor's clock and marks: the time in the open file's own seconds, and the in and out marks set on each
// file. The monitor registers how to seek its element; the transcript and the marks call `seek`, as the programme
// player is sought through the session.
import { SvelteMap } from 'svelte/reactivity';
import type { SourceMarks } from '#lib/timeline/placement.js';

/**
 * Whether the transport keys and marks act on the source monitor: it is open, and it is not beside the programme with
 * the focus elsewhere.
 */
export function sourceHasKeys(session: {
  sourceMediaId?: string | null;
  sideBySide?: boolean;
  sourceFocused?: boolean;
}): boolean {
  return !!session.sourceMediaId && (!session.sideBySide || !!session.sourceFocused);
}

export class SourceMonitorState {
  /** Seconds into the file shown in the source monitor. */
  time = $state(0);

  readonly #marks = new SvelteMap<string, SourceMarks>();
  #seekHandler: ((time: number) => void) | null = null;
  /** The element's own clock: it reports its time only a few times a second while it plays. */
  #clock: (() => number) | null = null;
  /** Where to start once the monitor shows the file (a deep link arrives before the monitor exists). */
  #cued: number | null = null;

  onSeek(handler: (time: number) => void, clock?: () => number): () => void {
    this.#seekHandler = handler;
    this.#clock = clock ?? null;
    if (this.#cued !== null) {
      const time = this.#cued;
      this.#cued = null;
      this.seek(time);
    }
    return () => {
      if (this.#seekHandler !== handler) return;
      this.#seekHandler = null;
      this.#clock = null;
    };
  }

  seek(time: number): void {
    this.time = Math.max(0, time);
    this.#seekHandler?.(this.time);
  }

  /** Shows `time` once the monitor is ready, and marks `time` to `end` on the file when there is an end. */
  cue(mediaId: string, time: number, end: number | null): void {
    if (end !== null && end > time) this.mark(mediaId, time, end);
    this.#cued = Math.max(0, time);
  }

  /** Set both marks on a file. */
  mark(mediaId: string, start: number, end: number): void {
    this.#marks.set(mediaId, { in: start, out: end });
  }

  marksOf(mediaId: string): SourceMarks {
    return this.#marks.get(mediaId) ?? {};
  }

  /** Mark in at the monitor's time; an out mark before it no longer holds. */
  markIn(mediaId: string): void {
    this.#read();
    const { out } = this.marksOf(mediaId);
    this.#marks.set(mediaId, {
      in: this.time,
      ...(out !== undefined && out > this.time && { out }),
    });
  }

  /** Mark out at the monitor's time; an in mark after it no longer holds. */
  markOut(mediaId: string): void {
    this.#read();
    const { in: start } = this.marksOf(mediaId);
    this.#marks.set(mediaId, {
      ...(start !== undefined && start < this.time && { in: start }),
      out: this.time,
    });
  }

  #read(): void {
    if (this.#clock) this.time = this.#clock();
  }

  clearMarks(mediaId: string): void {
    this.#marks.delete(mediaId);
  }
}
