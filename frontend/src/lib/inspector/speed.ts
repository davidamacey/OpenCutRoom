// Speed, reverse, freeze and speed ramps. They change how long a clip plays, so the clip's linked sound or picture
// changes with it and what follows on those tracks moves to fit; other tracks stay where they are.
import {
  clipEnd,
  type MediaClip,
  type SpeedKeyframe,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { updateOps } from '#lib/timeline/patch.js';
import { expandWithLinkedClips } from '#lib/timeline/linked.js';
import { EPSILON } from '#lib/timeline/overlap.js';
import { clamp, RANGES } from './numbers';

export type Retime = (clip: MediaClip) => Partial<MediaClip>;

export function retimeOps(
  timeline: Timeline,
  clipId: string,
  change: Retime,
  fps: number
): TimelineOp[] {
  const ids = expandWithLinkedClips([clipId], timeline, fps);
  const updates: TimelineOp[] = [];
  const moves: TimelineOp[] = [];
  for (const track of timeline.tracks) {
    const grown: { end: number; by: number }[] = [];
    for (const clip of track.clips) {
      if (!ids.has(clip.id) || clip.kind !== 'media') continue;
      const after = { ...clip, ...change(clip) };
      updates.push(...updateOps(clip, after));
      grown.push({ end: clipEnd(clip), by: clipEnd(after) - clipEnd(clip) });
    }
    if (!grown.length) continue;
    for (const clip of track.clips) {
      const shift = grown
        .filter((g) => g.end <= clip.timelineIn + EPSILON)
        .reduce((sum, g) => sum + g.by, 0);
      if (Math.abs(shift) <= EPSILON) continue;
      moves.push({ op: 'moveClip', clipId: clip.id, timelineIn: clip.timelineIn + shift });
    }
  }
  return [...updates, ...moves];
}

/** A flat speed takes any ramp off. */
export const flatSpeed = (speed: number): Retime => {
  const held = clamp(speed, RANGES.speed);
  return () => ({ speed: held, speedKeyframes: undefined });
};

export const reversed =
  (on: boolean): Retime =>
  () => ({ reverse: on || undefined });

export const frozen =
  (on: boolean): Retime =>
  () => ({ freezeFrame: on || undefined });

/** Set the ramp's speed at `time` seconds into the clip, or take that key off when `speed` is null. */
export const rampKey =
  (time: number, speed: number | null, ease: SpeedKeyframe['ease'] = 'easeInOut'): Retime =>
  (clip) => {
    const keys = (clip.speedKeyframes ?? []).filter((k) => Math.abs(k.time - time) > 0.02);
    if (speed !== null) keys.push({ time, speed: clamp(speed, RANGES.speed), ease });
    keys.sort((a, b) => a.time - b.time);
    return { speedKeyframes: keys.length ? keys : undefined };
  };
