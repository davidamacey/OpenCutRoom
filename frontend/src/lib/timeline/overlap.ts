// What placing a clip over others does to them, and the gaps a track has.
// Ported from OpenLTXUI (run_ltx2 frontend/src/lib/timeline/overlap.ts); the result here is engine ops.
import {
  clipEnd,
  newId,
  splitClip,
  trimHead,
  trimTail,
  type TimeRange,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { updateOps } from './patch';

/** Times closer than this are the same instant. */
export const EPSILON = 1e-6;

/**
 * Tracks a ripple over `range` may move: those holding one of the `own` clips, and those with no other clip playing
 * across it. A track with a clip across it (a music bed, a title above, the A-roll under B-roll) is left alone, since
 * closing or opening time there would cut a hole in that clip or stretch it, and so is a locked track, which the
 * engine keeps as it is. An adjustment clip across it plays nothing: the engine keeps it over the same footage. A
 * point (`start === end`) is a gap opened there.
 */
export function rippleTrackIds(
  tracks: readonly Track[],
  range: TimeRange,
  own: ReadonlySet<string>
): string[] {
  return tracks
    .filter(
      (t) =>
        !t.locked &&
        (t.clips.some((c) => own.has(c.id)) ||
          !t.clips.some(
            (c) =>
              c.kind !== 'adjustment' &&
              c.timelineIn < range.end - EPSILON &&
              clipEnd(c) > range.start + EPSILON
          ))
    )
    .map((t) => t.id);
}

/**
 * Ops that make room on `track` for a clip at `placed`: a covered clip is removed, one met at an end is trimmed
 * there, and one the placed clip lands inside is split in two. The clips in `ignore` are the ones being placed.
 */
export function resolveOverlaps(
  track: Track,
  placed: TimeRange,
  ignore: ReadonlySet<string>
): TimelineOp[] {
  const ops: TimelineOp[] = [];
  for (const clip of track.clips) {
    if (ignore.has(clip.id)) continue;
    const start = clip.timelineIn;
    const end = clipEnd(clip);
    if (end <= placed.start + EPSILON || start >= placed.end - EPSILON) continue;
    const headCovered = placed.start <= start + EPSILON;
    const tailCovered = placed.end >= end - EPSILON;
    if (headCovered && tailCovered) ops.push({ op: 'removeClip', clipId: clip.id });
    else if (headCovered) ops.push(...updateOps(clip, trimHead(clip, placed.end)));
    else if (tailCovered) ops.push(...updateOps(clip, trimTail(clip, placed.start)));
    else {
      const rightId = newId('clip');
      const [, right] = splitClip(clip, placed.start, rightId);
      ops.push({ op: 'splitClip', clipId: clip.id, at: placed.start, newClipId: rightId });
      ops.push(...updateOps(right, trimHead(right, placed.end)));
    }
  }
  return ops;
}

/** The stretches of `track` before its last clip that nothing plays in. */
export function findGaps(track: Track): TimeRange[] {
  const gaps: TimeRange[] = [];
  let reached = 0;
  for (const clip of [...track.clips].sort((a, b) => a.timelineIn - b.timelineIn)) {
    // Shorter than 10 ms is rounding, not a gap.
    if (clip.timelineIn - reached > 0.01) gaps.push({ start: reached, end: clip.timelineIn });
    reached = Math.max(reached, clipEnd(clip));
  }
  return gaps;
}
