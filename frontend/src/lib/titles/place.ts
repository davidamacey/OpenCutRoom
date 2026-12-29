// Putting a title on the timeline: over the picture, and in the same clip when it is drawn again.
import { findClipLocation, makeMediaClip, type Timeline, type TimelineOp } from '@scarlet/timeline';
import { trackAbove } from '#lib/timeline/edits.js';

/** The ops that lay a title at `at`, over every picture playing then. */
export function titleOps(
  timeline: Timeline,
  mediaId: string,
  at: number,
  seconds: number
): { ops: TimelineOp[]; clipId: string } {
  const { track, ops } = trackAbove(timeline, { start: at, end: at + seconds });
  const clip = makeMediaClip(mediaId, 0, seconds, at);
  return {
    ops: [...ops, { op: 'overwriteClip', trackId: track.id, clip }],
    clipId: clip.id,
  };
}

/** How long the clip may be before it runs into the next one of its track; null when it is gone. */
export function titleRoom(timeline: Timeline, clipId: string): number | null {
  const found = findClipLocation(timeline, clipId);
  if (!found) return null;
  const { timelineIn } = found.clip;
  const next = found.track.clips
    .filter((c) => c.id !== clipId && c.timelineIn > timelineIn)
    .map((c) => c.timelineIn);
  return Math.min(...next) - timelineIn;
}

/** Point a placed title at its newly drawn graphic, keeping its place and whatever else was done to the clip. */
export function retitleOps(clipId: string, mediaId: string, seconds: number): TimelineOp[] {
  const patch = { mediaId, sourceIn: 0, sourceOut: seconds, speed: 1 };
  return [{ op: 'updateClip', clipId, patch }];
}
