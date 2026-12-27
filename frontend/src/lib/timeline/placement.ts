// Putting a source on the timeline by hand: Insert, Overwrite, Append and a drop from the media bin. Every placement's
// ops are built in `placeOps`, as the engine's three-point edits (insertClip, overwriteClip: Scarlet trimOps.ts).
import {
  clipEnd,
  detachedAudioClip,
  makeMediaClip,
  newId,
  type MediaAsset,
  type MediaClip,
  type TimeRange,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { newTrack, type TrackTarget } from './edits';
import { EPSILON, rippleTrackIds } from './overlap';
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
  /** Where footage's sound goes on its own, linked to its silent picture; absent, the picture clip plays it. */
  sound?: TrackTarget;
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
 * Where a source goes: the track asked for when it is of the right kind (null when it is not), else the first unlocked
 * track of that kind, else a new one.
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
  const first = timeline.tracks.find((t) => t.kind === kind && !t.locked);
  return first ? { trackId: first.id } : { create: newTrack(kind, kind === 'audio' ? 'A1' : 'V1') };
}

/**
 * Where detached sound goes: the first unlocked audio track with nothing playing over `range`, else a new one. A point
 * (`start === end`) asks only that nothing plays across it, as an insert there does.
 */
export function soundDestination(timeline: Timeline, range: TimeRange): TrackTarget {
  const free = timeline.tracks.find(
    (t) =>
      t.kind === 'audio' &&
      !t.locked &&
      !t.clips.some((c) => c.timelineIn < range.end - EPSILON && clipEnd(c) > range.start + EPSILON)
  );
  if (free) return { trackId: free.id };
  const count = timeline.tracks.filter((t) => t.kind === 'audio').length;
  return { create: newTrack('audio', `A${count + 1}`) };
}

const targetTrack = (timeline: Timeline, target: TrackTarget): Track | undefined =>
  'create' in target ? target.create : timeline.tracks.find((t) => t.id === target.trackId);

/** Where Append puts a clip: after the last clip of the track. */
export function trackEnd(timeline: Timeline, target: TrackTarget): number {
  const clips = targetTrack(timeline, target)?.clips ?? [];
  return clips.reduce((end, c) => Math.max(end, clipEnd(c)), 0);
}

const trackIdOf = (target: TrackTarget): string =>
  'create' in target ? target.create.id : target.trackId;

/**
 * The ops that put `span` of a source on the timeline at `at`. Overwrite lays the clip over what is there, which is
 * trimmed or split around it, and moves nothing. Insert opens a gap the clip's length on the target track and on every
 * unlocked track with nothing playing across that point (a music bed across it stays whole, as ripple edits leave it),
 * and lays the clip in it. With `sound`, footage with sound goes as a silent picture and its sound on that track,
 * linked as one shot.
 */
export function placeOps(
  timeline: Timeline,
  placement: Placement
): { ops: TimelineOp[]; clipId: string } {
  const { asset, span, at, mode, target, sound } = placement;
  const picture = makeMediaClip(asset.id, span.sourceIn, span.sourceOut, at);
  const ops: TimelineOp[] = [];
  if ('create' in target) ops.push({ op: 'addTrack', track: target.create });
  const lay: { trackId: string; clip: MediaClip }[] = [
    { trackId: trackIdOf(target), clip: picture },
  ];
  if (sound && asset.kind === 'video' && asset.hasAudio) {
    if ('create' in sound) ops.push({ op: 'addTrack', track: sound.create });
    const link = newId('link');
    lay[0].clip = { ...picture, volume: 0, link };
    lay.push({
      trackId: trackIdOf(sound),
      clip: { ...detachedAudioClip(picture, newId('clip')), link },
    });
  }
  if (mode === 'insert') {
    const [first, ...rest] = lay;
    const others = rippleTrackIds(timeline.tracks, { start: at, end: at }, new Set());
    const trackIds = [...new Set([...lay.map((l) => l.trackId), ...others])];
    ops.push({ op: 'insertClip', trackId: first.trackId, clip: first.clip, trackIds });
    for (const l of rest) ops.push({ op: 'overwriteClip', trackId: l.trackId, clip: l.clip });
  } else {
    for (const l of lay) ops.push({ op: 'overwriteClip', trackId: l.trackId, clip: l.clip });
  }
  return { ops, clipId: picture.id };
}

/**
 * The start of a clip of `duration` seconds dropped `x` pixels from the timeline's left edge, snapped by its start
 * or its end to `points` within eight pixels (null when snapping is off).
 */
export function dropStart(
  x: number,
  pps: number,
  duration: number,
  points: readonly number[] | null,
  beats: readonly number[] = []
): { at: number; snapLine: number | null } {
  const start = Math.max(0, x / pps);
  if (!points) return { at: start, snapLine: null };
  const snapped = snapClipMove(start, duration, points, pps, beats);
  return { at: Math.max(0, snapped.value), snapLine: snapped.snapLine };
}
