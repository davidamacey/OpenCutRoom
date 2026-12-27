// Snapping while dragging. Ported from OpenLTXUI (run_ltx2 frontend/src/lib/timeline/snap.ts) to Scarlet's clips.
import { clipEnd, type Timeline } from '@scarlet/timeline';

export interface SnapResult {
  snapped: boolean;
  value: number;
  snapLine: number | null;
}

const SNAP_THRESHOLD_PX = 8;
/** Distances closer than this are equal: they differ by floating-point rounding only. */
const TIE = 1e-9;

/** Zero, every clip edge but those of `exclude`, and the `extra` times (playhead, markers, range), sorted. */
export function snapPoints(
  timeline: Timeline,
  exclude: Iterable<string>,
  extra: readonly number[] = []
): number[] {
  const dragged = new Set(exclude);
  const points = new Set<number>([0, ...extra]);
  for (const track of timeline.tracks) {
    for (const clip of track.clips) {
      if (dragged.has(clip.id)) continue;
      points.add(clip.timelineIn);
      points.add(clipEnd(clip));
    }
  }
  return [...points].sort((a, b) => a - b);
}

/**
 * `time` moved onto the nearest snap point within 8 pixels at this zoom. A beat is taken only when it is nearer than
 * every point: at equal distance the clip edge, playhead or marker wins.
 */
export function snapToEdge(
  time: number,
  points: readonly number[],
  pixelsPerSecond: number,
  beats: readonly number[] = []
): SnapResult {
  let closest: number | null = null;
  let distance = SNAP_THRESHOLD_PX / pixelsPerSecond;
  for (const point of points) {
    const d = Math.abs(time - point);
    if (d <= distance) {
      closest = point;
      distance = d;
    }
  }
  for (const beat of beats) {
    const d = Math.abs(time - beat);
    if (d < distance - TIE || (closest === null && d <= distance)) {
      closest = beat;
      distance = d;
    }
  }
  return closest === null
    ? { snapped: false, value: time, snapLine: null }
    : { snapped: true, value: closest, snapLine: closest };
}

/**
 * A moving clip snaps by its start, else by its end; `value` is the new start. A start on a beat gives way to an end
 * on a point that is no further off.
 */
export function snapClipMove(
  start: number,
  duration: number,
  points: readonly number[],
  pixelsPerSecond: number,
  beats: readonly number[] = []
): SnapResult {
  const end = start + duration;
  const left = snapToEdge(start, points, pixelsPerSecond, beats);
  if (left.snapped) {
    if (points.includes(left.value)) return left;
    const edge = snapToEdge(end, points, pixelsPerSecond);
    const nearer = Math.abs(end - edge.value) <= Math.abs(start - left.value) + TIE;
    return edge.snapped && nearer ? { ...edge, value: edge.value - duration } : left;
  }
  const right = snapToEdge(end, points, pixelsPerSecond, beats);
  if (right.snapped) return { ...right, value: right.value - duration };
  return left;
}
