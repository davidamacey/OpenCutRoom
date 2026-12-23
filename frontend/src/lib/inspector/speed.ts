// Speed, reverse, freeze and speed ramps. They change how long a clip plays, so what follows on its track moves to
// fit, and so does the linked sound or picture retimed with it; other tracks stay where they are.
import {
  clipEnd,
  findClipLocation,
  linkedPartners,
  type Clip,
  type MediaAsset,
  type MediaClip,
  type SpeedKeyframe,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { apartFrom, leftBehind, unlinkedFor } from '#lib/timeline/linked.js';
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
 * The clips an inspector retime of `clipId` changes: as in Final Cut, every clip selected. Its stills and graphics are
 * left out, which Final Cut can't retime either; the one edited is taken as it is.
 */
export function retimeIds(
  timeline: Timeline,
  clipId: string,
  selected: readonly string[],
  media: ReadonlyMap<string, MediaAsset>
): string[] {
  const others = selected.filter((id) => {
    const clip = findClipLocation(timeline, id)?.clip;
    const kind = clip?.kind === 'media' ? media.get(clip.mediaId)?.kind : undefined;
    return id !== clipId && kind !== 'image' && kind !== 'graphic';
  });
  return [clipId, ...others];
}

/**
 * The tracks a retime moves clips on: those with a retimed clip, and those of the linked partners a move takes along.
 * Each gets the ripples of the track that reached it.
 */
function rippledTracks(
  retimed: ReadonlyMap<Track, Ripple[]>,
  partnersOf: (clip: Clip) => ReturnType<typeof linkedPartners>
): Map<Track, Ripple[]> {
  // Walking a Map also visits what is added on the way, so a follower's own linked tracks follow.
  const rippled = new Map(retimed);
  for (const [track, ripples] of rippled) {
    for (const clip of track.clips) {
      if (Math.abs(shiftOf(clip, ripples)) <= EPSILON) continue;
      for (const partner of partnersOf(clip)) {
        if (!rippled.has(partner.track)) rippled.set(partner.track, ripples);
      }
    }
  }
  return rippled;
}

/**
 * How far each clip on the rippled tracks moves. It is its track's ripple, held back or pushed on where that would
 * overlap the clip before it (which is `grown` seconds longer) or part it from a linked partner: the two go the furthest
 * either needs. What follows such a clip is moved on by as much, so it keeps its distance.
 */
function shifts(
  rippled: ReadonlyMap<Track, Ripple[]>,
  grown: ReadonlyMap<Clip, number>,
  partnersOf: (clip: Clip) => ReturnType<typeof linkedPartners>
): Map<Clip, number> {
  const shift = new Map<Clip, number>();
  let changed = true;
  // Each pass carries a move one clip further; links crossing each other would never settle, and the engine refuses.
  const passes = [...rippled.keys()].reduce((n, t) => n + t.clips.length, 0);
  for (let pass = 0; changed && pass <= passes; pass++) {
    changed = false;
    for (const [track, ripples] of rippled) {
      let before: Clip | undefined;
      let held = 0;
      for (const clip of track.clips) {
        const wanted = shiftOf(clip, ripples);
        const room = before
          ? (shift.get(before) ?? 0) +
            (grown.get(before) ?? 0) -
            Math.max(0, clip.timelineIn - clipEnd(before))
          : -clip.timelineIn;
        const partners = partnersOf(clip).map((p) => p.clip);
        const to = Math.max(
          wanted + held,
          room,
          shift.get(clip) ?? -Infinity,
          ...partners.map((p) => shift.get(p) ?? -Infinity)
        );
        for (const moved of [clip, ...partners]) {
          if (Math.abs((shift.get(moved) ?? -Infinity) - to) <= EPSILON) continue;
          shift.set(moved, to);
          changed = true;
        }
        held = to - wanted;
        before = clip;
      }
    }
  }
  return shift;
}

/** Links that several clips of one track share, as the pieces a blade leaves of a shot do. */
function piecedLinks(timeline: Timeline): Set<string> {
  return new Set(
    timeline.tracks.flatMap((track) => {
      const links = track.clips.flatMap((c) => c.link ?? []);
      return links.filter((link, i) => links.indexOf(link) !== i);
    })
  );
}

/**
 * Retime the clips `ids`, and move what follows on their tracks to fit. A move takes a clip's linked clips along (the
 * engine does), so their tracks move to fit too, as under the engine's ripples. A linked clip not among `ids` stays at
 * its old length and is left where it is (the side of a pair retimed alone leaves it).
 */
export function retimeOps(
  timeline: Timeline,
  ids: readonly string[],
  change: Retime
): TimelineOp[] {
  const updates: TimelineOp[] = [];
  const retimed = new Map<Track, Ripple[]>();
  const grown = new Map<Clip, number>();
  for (const track of timeline.tracks) {
    for (const clip of track.clips) {
      if (!ids.includes(clip.id) || clip.kind !== 'media') continue;
      const after = { ...clip, ...change(clip) };
      updates.push(...updateOps(clip, after));
      const by = clipEnd(after) - clipEnd(clip);
      grown.set(clip, by);
      retimed.set(track, [...(retimed.get(track) ?? []), { end: clipEnd(clip), by }]);
    }
  }
  const left = leftBehind(timeline, ids);
  const partnersOf = (clip: Clip) =>
    left.has(clip.id) ? [] : linkedPartners(timeline, clip).filter((p) => !left.has(p.clip.id));
  const shift = shifts(rippledTracks(retimed, partnersOf), grown, partnersOf);
  const moved = [...shift].filter(([, by]) => Math.abs(by) > EPSILON).map(([clip]) => clip);
  const moves: TimelineOp[] = moved
    .sort((a, b) => a.timelineIn - b.timelineIn)
    .map((clip) => ({
      op: 'moveClip',
      clipId: clip.id,
      timelineIn: clip.timelineIn + shift.get(clip)!,
    }));
  const ops = [...updates, ...moves];
  if (!moves.length) return ops;
  // Moved one by one, a piece of a bladed shot can drag the piece beside its own partner: each goes to its place alone.
  const pieced = piecedLinks(timeline);
  const alone = new Map(
    moved.flatMap((c) => (c.link && pieced.has(c.link) ? [[c.id, c.link] as const] : []))
  );
  // A later piece that shares a link with a clip left out would drag it, unless they are apart for the move.
  return apartFrom(timeline, ids, unlinkedFor(alone, ops));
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
