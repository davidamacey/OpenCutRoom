// Putting a source on the timeline by hand: Insert, Overwrite, Append and a drop from the media bin. Every placement's
// ops are built in `placeOps`, from ops the engine accepts today (addTrack, rippleInsertGap, the overlap trims, addClip).
// Scarlet is to gain native insert and overwrite ops; when it does, only `placeOps` changes.
import {
  clipEnd,
  makeMediaClip,
  type MediaAsset,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { newTrack, type TrackTarget } from './edits';
import { EPSILON, resolveOverlaps, rippleTrackIds } from './overlap';
import { snapClipMove } from './snap';

export type PlaceMode = 'insert' | 'overwrite';

/** How long a still plays when it is placed. */
export const STILL_SECONDS = 5;

/** In and out marks on a source, in its own seconds. */
export interface SourceMarks {
  in?: number;
  out?: number;
}

export interface SourceSpan {
  sourceIn: number;
  sourceOut: number;
}

export interface Placement {
  asset: MediaAsset;
  span: SourceSpan;
  /** Timeline seconds where the clip starts. */
  at: number;
  mode: PlaceMode;
  target: TrackTarget;
}

/** The marked stretch of a source, the whole file without marks, or a still's set time; null when it is empty. */
export function sourceSpan(asset: MediaAsset, marks: SourceMarks | undefined): SourceSpan | null {
  const length =
    asset.kind === 'image' ? STILL_SECONDS : (asset.duration ?? asset.graphic?.duration);
  if (!length) return null;
  const sourceIn = Math.min(Math.max(0, marks?.in ?? 0), length);
  const sourceOut = Math.min(Math.max(sourceIn, marks?.out ?? length), length);
  return sourceOut - sourceIn > EPSILON ? { sourceIn, sourceOut } : null;
}

/** Sound goes on an audio track; pictures, stills and graphics on a video track. */
export const trackKindFor = (asset: MediaAsset): Track['kind'] =>
  asset.kind === 'audio' ? 'audio' : 'video';

/**
 * Where a source goes: the track asked for when it is of the right kind (null when it is not), else the first track
 * of that kind, else a new one.
 */
export function destination(
  timeline: Timeline,
  asset: MediaAsset,
  trackId: string | undefined
): TrackTarget | null {
  const kind = trackKindFor(asset);
  if (trackId) {
    const asked = timeline.tracks.find((t) => t.id === trackId);
    return asked && asked.kind === kind ? { trackId } : null;
  }
  const first = timeline.tracks.find((t) => t.kind === kind);
  return first
    ? { trackId: first.id }
    : { create: newTrack(kind, kind === 'audio' ? 'Audio 1' : 'Video 1') };
}

const targetTrack = (timeline: Timeline, target: TrackTarget): Track | undefined =>
  'create' in target ? target.create : timeline.tracks.find((t) => t.id === target.trackId);

/** Where Append puts a clip: after the last clip of the track. */
export function trackEnd(timeline: Timeline, target: TrackTarget): number {
  const clips = targetTrack(timeline, target)?.clips ?? [];
  return clips.reduce((end, c) => Math.max(end, clipEnd(c)), 0);
}

/**
 * The ops that put `span` of a source on the timeline at `at`. Overwrite trims or removes what the new clip lands
 * on and moves nothing. Insert opens a gap first, splitting the clip there: on the target track, and on every track
 * with nothing playing across that point (a music bed across it stays whole, as ripple edits leave it).
 */
export function placeOps(
  timeline: Timeline,
  placement: Placement
): { ops: TimelineOp[]; clipId: string } {
  const { asset, span, at, mode, target } = placement;
  const duration = span.sourceOut - span.sourceIn;
  const clip = makeMediaClip(asset.id, span.sourceIn, span.sourceOut, at);
  const ops: TimelineOp[] = [];
  if ('create' in target) ops.push({ op: 'addTrack', track: target.create });
  const trackId = 'create' in target ? target.create.id : target.trackId;
  if (mode === 'insert') {
    const others = rippleTrackIds(timeline.tracks, { start: at, end: at }, new Set());
    ops.push({
      op: 'rippleInsertGap',
      at,
      duration,
      trackIds: [...new Set([trackId, ...others])],
    });
  } else {
    const track = targetTrack(timeline, target);
    if (track && !('create' in target)) {
      ops.push(...resolveOverlaps(track, { start: at, end: at + duration }, new Set()));
    }
  }
  ops.push({ op: 'addClip', trackId, clip });
  return { ops, clipId: clip.id };
}

/**
 * The start of a clip of `duration` seconds dropped `x` pixels from the timeline's left edge, snapped by its start
 * or its end to `points` within eight pixels (null when snapping is off).
 */
export function dropStart(
  x: number,
  pps: number,
  duration: number,
  points: readonly number[] | null
): { at: number; snapLine: number | null } {
  const start = Math.max(0, x / pps);
  if (!points) return { at: start, snapLine: null };
  const snapped = snapClipMove(start, duration, points, pps);
  return { at: Math.max(0, snapped.value), snapLine: snapped.snapLine };
}
