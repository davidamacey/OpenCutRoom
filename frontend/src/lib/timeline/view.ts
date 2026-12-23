// Screen geometry of the timeline: lanes, ruler, zoom, and what of a clip needs a waveform or a picture.
import {
  clipEnd,
  type MediaClip,
  type Timeline,
  type Track,
  type TrackKind,
} from '@scarlet/timeline';

export const MIN_PPS = 0.2;
export const MAX_PPS = 600;

export interface Lane {
  id: string;
  kind: TrackKind;
  name: string;
  /** Null for a lane the timeline has no track for yet; dropping a clip on it makes one. */
  track: Track | null;
}

const DEFAULTS: Record<TrackKind, { count: number; name: (n: number) => string }> = {
  caption: { count: 1, name: () => 'Captions' },
  video: { count: 2, name: (n) => `V${n}` },
  audio: { count: 2, name: (n) => `A${n}` },
};

/** Captions, then video with the top layer (the last track) first, then audio. */
export function lanes(timeline: Timeline): Lane[] {
  const of = (kind: TrackKind): Lane[] => {
    const real: Lane[] = timeline.tracks
      .filter((t) => t.kind === kind)
      .map((t) => ({ id: t.id, kind, name: t.name, track: t }));
    const { count, name } = DEFAULTS[kind];
    for (let n = real.length + 1; n <= count; n++) {
      real.push({ id: `new:${kind}:${n}`, kind, name: name(n), track: null });
    }
    return real;
  };
  return [...of('caption'), ...of('video').reverse(), ...of('audio')];
}

const STEPS = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

/** Seconds between labelled ruler ticks, so that labels are at least 80 pixels apart. */
export function rulerStep(pps: number): number {
  return STEPS.find((s) => s * pps >= 80) ?? STEPS[STEPS.length - 1];
}

export function ticks(from: number, to: number, step: number): number[] {
  const out: number[] = [];
  for (let n = Math.ceil(from / step); n * step <= to; n++) out.push(n * step);
  return out;
}

/** Drawn past both sides of the view, so a short scroll shows no blank clips. */
const OVERSCAN_PX = 300;
/** The drawn window moves in steps this wide: a scroll inside a step draws nothing again. */
const WINDOW_STEP_PX = 256;

/**
 * The pixels of the timeline drawn for a view at `scrollLeft`: the view, the overscan past both sides, and rounded
 * out to whole steps, so that the clips, pictures and waveforms are worked out again only when a scroll crosses a step.
 */
export function visibleWindow(
  scrollLeft: number,
  viewWidth: number
): { start: number; end: number } {
  const step = (px: number, round: (n: number) => number) =>
    round(px / WINDOW_STEP_PX) * WINDOW_STEP_PX;
  return {
    start: Math.max(0, step(scrollLeft - OVERSCAN_PX, Math.floor)),
    end: step(scrollLeft + viewWidth + OVERSCAN_PX, Math.ceil),
  };
}

/** Zoom by `factor`, keeping the time under `x` (pixels from the left of the view) in place. */
export function zoomAround(
  pps: number,
  factor: number,
  x: number,
  scrollLeft: number
): { pps: number; scrollLeft: number } {
  const next = Math.min(MAX_PPS, Math.max(MIN_PPS, pps * factor));
  return { pps: next, scrollLeft: Math.max(0, ((scrollLeft + x) / pps) * next - x) };
}

export interface WaveTile {
  /** Source seconds. */
  from: number;
  to: number;
  /** Pixels from the clip's left edge. */
  x: number;
  width: number;
}

/** About this many pixels of waveform come with one request. */
const TILE_PX = 512;

/**
 * The waveform pieces of a clip between the timeline times `visibleFrom` and `visibleTo`. They sit on a grid in
 * source time, so trimming or moving a clip asks for nothing new.
 */
export function waveformTiles(
  clip: MediaClip,
  pps: number,
  visibleFrom: number,
  visibleTo: number
): WaveTile[] {
  const start = Math.max(visibleFrom, clip.timelineIn);
  const end = Math.min(visibleTo, clipEnd(clip));
  if (end <= start || clip.freezeFrame) return [];
  const length = 2 ** Math.ceil(Math.log2((TILE_PX / pps) * clip.speed));
  // Source time of the visible ends, in the clip's direction of play.
  const sourceAt = (t: number) =>
    clip.reverse
      ? clip.sourceOut - (t - clip.timelineIn) * clip.speed
      : clip.sourceIn + (t - clip.timelineIn) * clip.speed;
  const [a, b] = [sourceAt(start), sourceAt(end)].sort((x, y) => x - y);
  const tiles: WaveTile[] = [];
  for (let n = Math.floor(a / length); n * length < b; n++) {
    const from = Math.max(0, n * length);
    const to = (n + 1) * length;
    const offset = clip.reverse ? clip.sourceOut - to : from - clip.sourceIn;
    tiles.push({
      from,
      to,
      x: (offset / clip.speed) * pps,
      width: ((to - from) / clip.speed) * pps,
    });
  }
  return tiles;
}

export interface Thumbnail {
  x: number;
  /** Source seconds. */
  time: number;
}

/** One picture per `width` pixels of a clip, for the slots between the two visible timeline times. */
export function thumbnailSlots(
  clip: MediaClip,
  pps: number,
  visibleFrom: number,
  visibleTo: number,
  width: number
): Thumbnail[] {
  const length = (clipEnd(clip) - clip.timelineIn) * pps;
  const first = Math.max(0, Math.floor(((visibleFrom - clip.timelineIn) * pps) / width));
  const stop = Math.min(length, (visibleTo - clip.timelineIn) * pps);
  // Times sit on a grid in source time, half a slot or finer, so a trim or a slip drag asks for few new pictures and
  // the browser draws the others from what it has.
  const grid = 2 ** (Math.floor(Math.log2((width / pps) * clip.speed)) - 1);
  const out: Thumbnail[] = [];
  for (let n = first; n * width < stop; n++) {
    const into = (Math.min(n * width + width / 2, length) / pps) * clip.speed;
    const time = clip.freezeFrame
      ? clip.sourceIn
      : clip.reverse
        ? clip.sourceOut - into
        : clip.sourceIn + into;
    const snapped = clip.freezeFrame ? time : Math.floor(time / grid) * grid;
    out.push({ x: n * width, time: Math.max(0, snapped) });
  }
  return out;
}
