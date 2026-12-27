// Putting a title on the timeline: over the picture, and in the same clip when it is drawn again.
import {
  clipEnd,
  findClipLocation,
  makeMediaClip,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { newTrack } from '#lib/timeline/edits.js';
import { EPSILON } from '#lib/timeline/overlap.js';

/**
 * The ops that lay a title at `at`: on a free video track above everything playing then, else on a new one. Later
 * video tracks are drawn over earlier ones, and the first is the footage's own.
 */
export function titleOps(
  timeline: Timeline,
  mediaId: string,
  at: number,
  seconds: number
): { ops: TimelineOp[]; clipId: string } {
  const video = timeline.tracks.filter((t) => t.kind === 'video');
  const busy = video.findLastIndex((t) =>
    t.clips.some((c) => c.timelineIn < at + seconds - EPSILON && clipEnd(c) > at + EPSILON)
  );
  const free = video.slice(Math.max(1, busy + 1)).find((t) => !t.locked);
  const clip = makeMediaClip(mediaId, 0, seconds, at);
  const track = free ?? newTrack('video', `V${video.length + 1}`);
  const ops: TimelineOp[] = free ? [] : [{ op: 'addTrack', track }];
  ops.push({ op: 'overwriteClip', trackId: track.id, clip });
  return { ops, clipId: clip.id };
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
