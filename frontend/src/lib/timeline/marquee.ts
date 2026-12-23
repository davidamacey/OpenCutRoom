// What a selection box drawn over the timeline covers.
import { clipEnd, type Timeline } from '@scarlet/timeline';

/** The clips on the `laneIds` crossed that overlap the time from `from` to `to`. A locked track gives none. */
export function clipsInBox(
  timeline: Timeline,
  laneIds: readonly string[],
  from: number,
  to: number
): string[] {
  return timeline.tracks
    .filter((t) => !t.locked && laneIds.includes(t.id))
    .flatMap((t) => t.clips)
    .filter((c) => c.timelineIn < to && clipEnd(c) > from)
    .map((c) => c.id);
}
