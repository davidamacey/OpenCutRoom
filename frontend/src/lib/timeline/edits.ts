// Editing commands as engine ops: blade, delete, ripple delete, move and caption import.
import {
  clipEnd,
  clipRange,
  findClipLocation,
  linkedPartners,
  mergeRanges,
  newId,
  replayOnCopy,
  type Clip,
  type TimeRange,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { EPSILON, resolveOverlaps, rippleTrackIds } from './overlap';
import type { Cue } from './srt';

/** Where a dragged clip is dropped: a track there is, or one to make. */
export type TrackTarget = { trackId: string } | { create: Track };

const allClips = (timeline: Timeline): Clip[] => timeline.tracks.flatMap((t) => t.clips);

/**
 * The clips of `group` an engine edit names, without those the engine takes along as linked partners of one named
 * before them: naming both would make the edit twice.
 */
export function leaders<T extends { clip: Clip }>(timeline: Timeline, group: readonly T[]): T[] {
  const along = new Set<string>();
  return group.filter((p) => {
    if (along.has(p.clip.id)) return false;
    for (const partner of linkedPartners(timeline, p.clip)) along.add(partner.clip.id);
    return true;
  });
}

/**
 * Cut at `time`: the selected clips playing there or, when none is, every clip playing there on an unlocked track. An
 * adjustment clip is cut only when it is selected: a cut under it is no change of its look.
 */
export function splitOps(
  timeline: Timeline,
  selected: readonly string[],
  time: number,
  fps: number
): TimelineOp[] {
  const margin = 0.5 / fps;
  const open = timeline.tracks.filter((t) => !t.locked).flatMap((t) => t.clips);
  const under = open.filter(
    (c) => c.kind !== 'adjustment' && c.timelineIn + margin < time && clipEnd(c) - margin > time
  );
  const picked = allClips(timeline).filter(
    (c) => selected.includes(c.id) && c.timelineIn + margin < time && clipEnd(c) - margin > time
  );
  const cut = (picked.length ? picked : under).map((clip) => ({ clip }));
  return leaders(timeline, cut).map(({ clip }) => ({
    op: 'splitClip',
    clipId: clip.id,
    at: time,
    newClipId: newId('clip'),
  }));
}

/** Remove clips and leave the gaps. */
export function removeOps(timeline: Timeline, ids: readonly string[]): TimelineOp[] {
  return allClips(timeline)
    .filter((c) => ids.includes(c.id))
    .map((c) => ({ op: 'removeClip', clipId: c.id }));
}

/**
 * Remove time and close it up. With clips selected: the stretches they play, on their own tracks and on tracks with
 * nothing across the stretch, so a music bed, a title above or the A-roll under B-roll is not cut; nothing when they are
 * gone. With none selected: the marked range, from every track that is not locked.
 */
export function rippleDeleteOps(
  timeline: Timeline,
  ids: readonly string[],
  range: TimeRange | null
): TimelineOp[] {
  const picked = allClips(timeline).filter((c) => ids.includes(c.id));
  if (!ids.length) {
    if (!range || range.end - range.start <= EPSILON) return [];
    // A locked track keeps its time; the others close up.
    const open = timeline.tracks.filter((t) => !t.locked).map((t) => t.id);
    const trackIds = open.length < timeline.tracks.length ? { trackIds: open } : {};
    return [{ op: 'rippleDelete', start: range.start, end: range.end, ...trackIds }];
  }
  const own = new Set(picked.map((c) => c.id));
  // Last first, so the earlier stretches are still where they were.
  return mergeRanges(picked.map(clipRange))
    .filter((r) => r.end - r.start > EPSILON)
    .reverse()
    .map((r) => ({
      op: 'rippleDelete',
      start: r.start,
      end: r.end,
      trackIds: rippleTrackIds(timeline.tracks, r, own),
    }));
}

/**
 * Move `ids` by `delta` seconds, the dragged clip (`anchorId`) and those on its track also onto `target`. What a
 * moved clip lands on is overwritten.
 */
export function moveOps(
  timeline: Timeline,
  ids: readonly string[],
  anchorId: string,
  delta: number,
  target: TrackTarget | null
): TimelineOp[] {
  const anchor = findClipLocation(timeline, anchorId);
  if (!anchor) return [];
  const moving = [...new Set([anchorId, ...ids])].flatMap(
    (id) => findClipLocation(timeline, id) ?? []
  );
  const shift = Math.max(delta, -Math.min(...moving.map((m) => m.clip.timelineIn)));

  let destination: Track = anchor.track;
  if (target) {
    const found =
      'create' in target ? target.create : timeline.tracks.find((t) => t.id === target.trackId);
    if (!found || found.kind !== anchor.track.kind) return [];
    destination = found;
  }
  const changesTrack = destination.id !== anchor.track.id;
  if (Math.abs(shift) <= EPSILON && !changesTrack) return [];

  const ops: TimelineOp[] = [];
  if (target && 'create' in target) ops.push({ op: 'addTrack', track: target.create });
  const ignore = new Set(moving.map((m) => m.clip.id));
  // Each placement is resolved against what the earlier ones left: two moved clips can land on one clip.
  let working = timeline;
  for (const { clip, track } of moving) {
    const to = track.id === anchor.track.id ? destination : track;
    const onto = working.tracks.find((t) => t.id === to.id);
    // A track still to be made is empty.
    if (!onto) continue;
    const start = clip.timelineIn + shift;
    const room = resolveOverlaps(
      onto,
      { start, end: start + clipEnd(clip) - clip.timelineIn },
      ignore
    );
    ops.push(...room);
    working = replayOnCopy(working, room);
  }
  for (const { clip, track } of moving) {
    ops.push({
      op: 'moveClip',
      clipId: clip.id,
      timelineIn: clip.timelineIn + shift,
      ...(changesTrack && track.id === anchor.track.id && { trackId: destination.id }),
    });
  }
  return ops;
}

/** The track imported captions go on. */
export const captionTrack = (timeline: Timeline): Track | undefined =>
  timeline.tracks.find((t) => t.kind === 'caption');

/** Add imported cues to the first caption track, or put them in place of its captions, making one when there is none. */
export function captionImportOps(
  timeline: Timeline,
  cues: readonly Cue[],
  replace = false
): TimelineOp[] {
  if (!cues.length) return [];
  const existing = captionTrack(timeline);
  const track: Track = existing ?? newTrack('caption', 'Captions');
  const ops: TimelineOp[] = existing ? [] : [{ op: 'addTrack', track }];
  if (replace) for (const { id } of track.clips) ops.push({ op: 'removeClip', clipId: id });
  for (const cue of cues) {
    ops.push({
      op: 'addClip',
      trackId: track.id,
      clip: {
        kind: 'caption',
        id: newId('clip'),
        timelineIn: cue.start,
        timelineOut: cue.end,
        text: cue.text,
        enabled: true,
      },
    });
  }
  return ops;
}

/**
 * A video track over every picture playing in `range`: one that is free there, else a new one, made by `ops`. Later
 * video tracks are drawn over earlier ones, and the first is the footage's own.
 */
export function trackAbove(
  timeline: Timeline,
  range: TimeRange
): { track: Track; ops: TimelineOp[] } {
  const video = timeline.tracks.filter((t) => t.kind === 'video');
  const busy = video.findLastIndex((t) =>
    t.clips.some((c) => c.timelineIn < range.end - EPSILON && clipEnd(c) > range.start + EPSILON)
  );
  const free = video.slice(Math.max(1, busy + 1)).find((t) => !t.locked);
  if (free) return { track: free, ops: [] };
  const track = newTrack('video', `V${video.length + 1}`);
  return { track, ops: [{ op: 'addTrack', track }] };
}

export function newTrack(kind: Track['kind'], name: string): Track {
  return { id: newId('track'), kind, name, muted: false, hidden: false, clips: [] };
}
