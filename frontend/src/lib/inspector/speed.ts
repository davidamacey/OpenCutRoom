// Speed, reverse, freeze and speed ramps. They change how long a clip plays, so what follows on its track moves to
// fit, and so does the linked sound or picture retimed with it; other tracks stay where they are.
import {
  clipEnd,
  linkedPartners,
  type Clip,
  type MediaClip,
  type SpeedKeyframe,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { apartFrom } from '#lib/timeline/linked.js';
import { updateOps } from '#lib/timeline/patch.js';
import { EPSILON } from '#lib/timeline/overlap.js';
import { clamp, RANGES } from './numbers';

export type Retime = (clip: MediaClip) => Partial<MediaClip>;

/** A ripple on one track: clips from `end` on move `by` seconds. */
interface Ripple {
  end: number;
  by: number;
}

const shiftOf = (clip: Clip, ripples: readonly Ripple[]) =>
  ripples.filter((r) => r.end <= clip.timelineIn + EPSILON).reduce((sum, r) => sum + r.by, 0);

/**
 * Retime the clips `ids`, and move what follows on their tracks to fit. A move takes a clip's linked clips along (the
 * engine does), so their tracks move to fit too, as under the engine's ripples. Such a track keeps a clip at its old
 * length (the side of a pair retimed alone leaves it), so everything closes up only as far as that track can.
 */
export function retimeOps(
  timeline: Timeline,
  ids: readonly string[],
  change: Retime
): TimelineOp[] {
  const updates: TimelineOp[] = [];
  const retimed = new Map<Track, Ripple[]>();
  for (const track of timeline.tracks) {
    for (const clip of track.clips) {
      if (!ids.includes(clip.id) || clip.kind !== 'media') continue;
      const after = { ...clip, ...change(clip) };
      updates.push(...updateOps(clip, after));
      const ripple = { end: clipEnd(clip), by: clipEnd(after) - clipEnd(clip) };
      retimed.set(track, [...(retimed.get(track) ?? []), ripple]);
    }
  }
  // Walking a Map also visits what is added on the way, so a follower's own linked tracks follow.
  const rippled = new Map(retimed);
  let room = Infinity;
  for (const [track, ripples] of rippled) {
    const moving = track.clips.filter((c) => Math.abs(shiftOf(c, ripples)) > EPSILON);
    for (const clip of moving) {
      for (const partner of linkedPartners(timeline, clip)) {
        if (!rippled.has(partner.track)) rippled.set(partner.track, ripples);
      }
    }
    if (retimed.has(track) || !moving.length) continue;
    const first = Math.min(...moving.map((c) => c.timelineIn));
    const stays = track.clips.filter((c) => c.timelineIn < first).map(clipEnd);
    room = Math.min(room, first - Math.max(0, ...stays));
  }
  const moves: TimelineOp[] = [];
  for (const [track, ripples] of rippled) {
    for (const clip of track.clips) {
      const shift = Math.max(shiftOf(clip, ripples), -Math.max(0, room));
      if (Math.abs(shift) <= EPSILON) continue;
      moves.push({ op: 'moveClip', clipId: clip.id, timelineIn: clip.timelineIn + shift });
    }
  }
  const ops = [...updates, ...moves];
  // A later piece that shares a link with a clip left out would drag it, unless they are apart for the move.
  return moves.length ? apartFrom(timeline, ids, ops) : ops;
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
