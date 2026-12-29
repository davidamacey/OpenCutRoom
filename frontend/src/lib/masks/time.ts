// The clip's clock and its file's. A mask counts whole microseconds from the file's start
// (`docs/design/13_mask_contract.md`), so trims, speed and reverse are worked out here and nowhere else on the page.
import {
  clipEnd,
  mediaSourceAt,
  mediaSourceToTimeline,
  mediaSourceWindow,
  type MediaClip,
} from '@scarlet/timeline';
import type { TimeRange } from '#lib/editor/session.svelte.js';

export const MICROS = 1_000_000;
/** A moment into the frame shown, so a rounded frame time never names the frame before it; in reverse it is the one shown too. */
const INSIDE = 0.001;

export interface Moment {
  /** Seconds into the clip. */
  local: number;
  /** The second of the file shown then. */
  source: number;
  /** The same as a mask request gives it. */
  timeUs: number;
}

/** The frame of the clip under the playhead; null while the playhead is off the clip. */
export function momentAt(clip: MediaClip, playhead: number, fps: number): Moment | null {
  const frame = Math.floor(playhead * fps + 1e-7) / fps;
  const end = clipEnd(clip);
  if (frame <= clip.timelineIn - 1 / fps || frame >= end - 1e-6) return null;
  const at = Math.max(frame, clip.timelineIn);
  const played = clip.freezeFrame ? clip.sourceIn + INSIDE : mediaSourceAt(clip, at + INSIDE);
  const source = Math.max(clip.sourceIn, Math.min(clip.sourceOut - INSIDE, played));
  const timeUs = Math.round(source * MICROS);
  return { local: at - clip.timelineIn, source: timeUs / MICROS, timeUs };
}

/** Where the clip plays a second of its file, on the timeline and within the clip. */
export function playedAt(clip: MediaClip, source: number): number {
  const at = mediaSourceToTimeline(clip, source);
  return Math.min(clipEnd(clip), Math.max(clip.timelineIn, at));
}

export interface FileRange {
  start_us: number;
  end_us: number;
}

/** The part of the file the clip plays during `range` (timeline seconds), or all it plays; null when that is nothing. */
export function fileRange(clip: MediaClip, range?: TimeRange | null): FileRange | null {
  const from = Math.max(clip.timelineIn, range?.start ?? clip.timelineIn);
  const to = Math.min(clipEnd(clip), range?.end ?? Infinity);
  if (to <= from) return null;
  const { start, end } = mediaSourceWindow(clip, from - clip.timelineIn, to - from);
  const [start_us, end_us] = [Math.round(start * MICROS), Math.round(end * MICROS)];
  return end_us > start_us ? { start_us, end_us } : null;
}

export interface Cover {
  /** The part of the clip that has a mask, as shares of its length. */
  from: number;
  to: number;
  whole: boolean;
}

/** How much of the clip a mask covers that starts at second `start` of the file and lasts `length` seconds. */
export function covered(clip: MediaClip, start: number, length: number, fps: number): Cover {
  const duration = clipEnd(clip) - clip.timelineIn;
  if (clip.freezeFrame) {
    const held = clip.sourceIn >= start - 1 / fps && clip.sourceIn < start + length;
    return { from: 0, to: held ? 1 : 0, whole: held };
  }
  const ends = [playedAt(clip, start), playedAt(clip, start + length)];
  const from = (Math.min(...ends) - clip.timelineIn) / duration;
  const to = (Math.max(...ends) - clip.timelineIn) / duration;
  // Half a frame at either end is the file's clock against the project's.
  const slack = 1.5 / fps / duration;
  return { from, to, whole: from <= slack && to >= 1 - slack };
}
