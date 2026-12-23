// Trim math (trim, ripple, roll, slip, slide): how far an edit may go, as the engine's own ops. The engine's trim family
// (rippleTrim, rollEdit, slipClip, slideClip) makes the edit and takes linked clips along (Scarlet trimOps.ts, links.ts);
// a plain trim is an updateClip, which changes one clip. Times are timeline seconds.
import {
  clipDuration,
  clipEnd,
  findClipLocation,
  linkedPartners,
  playsInto,
  replayOnCopy,
  slideNeighbours,
  withHeadAt,
  withTailAt,
  type Clip,
  type MediaAsset,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { apartFrom } from './linked';
import { EPSILON, rippleTrackIds } from './overlap';
import { updateOps } from './patch';

export type Edge = 'head' | 'tail';

export interface EditContext {
  timeline: Timeline;
  media: ReadonlyMap<string, MediaAsset>;
  fps: number;
}

export const mediaById = (media: readonly MediaAsset[]): EditContext['media'] =>
  new Map(media.map((m) => [m.id, m]));

interface Placed {
  clip: Clip;
  track: Track;
}

/** How far a change may go, as a signed offset in timeline seconds. */
interface Bounds {
  min: number;
  max: number;
}

const unbounded = (): Bounds => ({ min: -Infinity, max: Infinity });

function narrow(bounds: Bounds, min: number, max: number): void {
  bounds.min = Math.max(bounds.min, min);
  bounds.max = Math.min(bounds.max, max);
}

/** `value` held inside `bounds`. Bounds that exclude zero come from rounding and mean "no change". */
function held(value: number, bounds: Bounds): number {
  return Math.min(Math.max(value, Math.min(0, bounds.min)), Math.max(0, bounds.max));
}

/** Timeline seconds of unused source before the head and after the tail. */
export function handles(clip: Clip, media: EditContext['media']): { head: number; tail: number } {
  const free = { head: Infinity, tail: Infinity };
  if (clip.kind !== 'media') return free;
  const asset = media.get(clip.mediaId);
  // A still shows for as long as it is asked to, and so does a held frame.
  if (clip.freezeFrame || asset?.kind === 'image') return free;
  if (asset?.kind === 'graphic' && asset.duration === undefined) return free;
  // A speed ramp's source clock is not extended here, and an unmeasured file has no known room.
  if (clip.speedKeyframes?.length) return { head: 0, tail: 0 };
  const before = clip.sourceIn / clip.speed;
  const after = Math.max(0, (asset?.duration ?? clip.sourceOut) - clip.sourceOut) / clip.speed;
  return clip.reverse ? { head: after, tail: before } : { head: before, tail: after };
}

/** A picture that shows one frame for as long as it is asked to: its footage is only a length. */
const isStill = (clip: Clip, media: EditContext['media']): boolean =>
  clip.kind === 'media' && !clip.freezeFrame && media.get(clip.mediaId)?.kind === 'image';

/**
 * `clip` with one edge at `time`, as the engine's trims make it. Lengthening needs room (see `handles`); a still keeps
 * starting at its first frame, since the footage window of a picture is only its length.
 */
export function withEdge(clip: Clip, edge: Edge, time: number, media: EditContext['media']): Clip {
  const next = edge === 'head' ? withHeadAt(clip, time) : withTailAt(clip, time);
  if (next.kind !== 'media' || next.sourceIn >= 0 || !isStill(next, media)) return next;
  return { ...next, sourceIn: 0, sourceOut: next.sourceOut - next.sourceIn };
}
const edgeTime = (clip: Clip, edge: Edge) => (edge === 'head' ? clip.timelineIn : clipEnd(clip));

function placed(ctx: EditContext, ids: Iterable<string>): Placed[] {
  return [...ids].flatMap((id) => findClipLocation(ctx.timeline, id) ?? []);
}

/** The clips of `ids` whose `edge` is where the dragged clip's is: they are trimmed with it. */
function sharing(ctx: EditContext, ids: string[], clipId: string, edge: Edge): Placed[] {
  const anchor = findClipLocation(ctx.timeline, clipId);
  if (!anchor) return [];
  const at = edgeTime(anchor.clip, edge);
  return placed(ctx, new Set([clipId, ...ids])).filter(
    (p) => Math.abs(edgeTime(p.clip, edge) - at) <= 0.5 / ctx.fps
  );
}

/**
 * The clips of `group` the edit names, without those the engine takes along as linked partners of one named before
 * them: naming both would make the edit twice.
 */
function leaders(ctx: EditContext, group: readonly Placed[]): Placed[] {
  const along = new Set<string>();
  return group.filter((p) => {
    if (along.has(p.clip.id)) return false;
    for (const partner of linkedPartners(ctx.timeline, p.clip)) along.add(partner.clip.id);
    return true;
  });
}

/**
 * Offsets of a head or tail that keep the clip at least a frame long and inside its source. In the engine's own edits
 * a still's head reaches back only as far as its footage starts, which is all the engine lets it.
 */
function edgeBounds(ctx: EditContext, clip: Clip, edge: Edge, engineEdit = false): Bounds {
  const shortest = Math.max(0, clipDuration(clip) - 1 / ctx.fps);
  let room = handles(clip, ctx.media)[edge];
  if (engineEdit && edge === 'head' && clip.kind === 'media' && isStill(clip, ctx.media)) {
    room = clip.sourceIn / clip.speed;
  }
  return edge === 'head' ? { min: -room, max: shortest } : { min: -shortest, max: room };
}

/** Trim one edge without moving anything else. It stops at the neighbouring clip. */
export function trimOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  edge: Edge,
  time: number
): TimelineOp[] {
  const group = sharing(ctx, ids, clipId, edge);
  if (!group.length) return [];
  const bounds = unbounded();
  for (const p of group) {
    const own = edgeBounds(ctx, p.clip, edge);
    narrow(bounds, own.min, own.max);
    const at = edgeTime(p.clip, edge);
    for (const c of p.track.clips) {
      if (c.id === p.clip.id) continue;
      if (edge === 'head' && c.timelineIn < p.clip.timelineIn) {
        narrow(bounds, Math.min(0, clipEnd(c) - at), Infinity);
      }
      if (edge === 'tail' && c.timelineIn > p.clip.timelineIn) {
        narrow(bounds, -Infinity, Math.max(0, c.timelineIn - at));
      }
    }
    if (edge === 'head') narrow(bounds, -at, Infinity);
  }
  const delta = held(time - edgeTime(group[0].clip, edge), bounds);
  return group.flatMap((p) =>
    updateOps(p.clip, withEdge(p.clip, edge, edgeTime(p.clip, edge) + delta, ctx.media))
  );
}

/**
 * Trim one edge and move everything after it, so no gap or overlap is left: one `rippleTrim`, on the tracks with the
 * clips trimmed and those with nothing playing across the edit (a music bed stays whole) that are not locked.
 */
export function rippleTrimOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  edge: Edge,
  time: number
): TimelineOp[] {
  const group = sharing(ctx, ids, clipId, edge);
  if (!group.length) return [];
  const bounds = unbounded();
  for (const p of group) {
    const own = edgeBounds(ctx, p.clip, edge, true);
    narrow(bounds, own.min, own.max);
  }
  const at = edgeTime(group[0].clip, edge);
  const delta = held(time - at, bounds);
  if (Math.abs(delta) <= EPSILON) return [];
  const shorter = edge === 'head' ? delta > 0 : delta < 0;
  const range = shorter
    ? { start: Math.min(at, at + delta), end: Math.max(at, at + delta) }
    : { start: at, end: at };
  const own = new Set(group.map((p) => p.clip.id));
  const trim: TimelineOp = {
    op: 'rippleTrim',
    clipId: group[0].clip.id,
    edge,
    delta,
    trackIds: rippleTrackIds(ctx.timeline.tracks, range, own),
  };
  return [trim, ...sameEdge(ctx, group, trim, edge)];
}

/**
 * The selected clips on other tracks whose edge was where the trimmed one's was, and that the engine does not link to
 * it (sound in sync with a picture, never linked), given its new edge. A shorter ripple has cut theirs already.
 */
function sameEdge(ctx: EditContext, group: Placed[], trim: TimelineOp, edge: Edge): TimelineOp[] {
  const linked = new Set(linkedPartners(ctx.timeline, group[0].clip).map((p) => p.clip.id));
  const others = group.slice(1).filter((p) => !linked.has(p.clip.id));
  if (!others.length) return [];
  let after: Timeline;
  try {
    after = replayOnCopy(ctx.timeline, [trim]);
  } catch {
    // The engine refuses the trim (a locked track, footage it lacks); the save says why.
    return [];
  }
  const anchor = findClipLocation(after, group[0].clip.id)?.clip;
  if (!anchor) return [];
  const target = edgeTime(anchor, edge);
  return others.flatMap((p) => {
    const now = findClipLocation(after, p.clip.id)?.clip;
    if (!now || Math.abs(edgeTime(now, edge) - target) <= EPSILON) return [];
    return updateOps(now, withEdge(now, edge, target, ctx.media));
  });
}

/** The cut on `edge` of a clip: the clip that plays into it, or the one it plays into. */
function cutAt(p: Placed, edge: Edge): { left: Clip; right: Clip } | null {
  const other = p.track.clips.find(
    (c) => c !== p.clip && (edge === 'tail' ? playsInto(p.clip, c) : playsInto(c, p.clip))
  );
  if (!other) return null;
  return edge === 'tail' ? { left: p.clip, right: other } : { left: other, right: p.clip };
}

/** Move the cut between a clip and the one it plays into: one gets longer by what the other loses. */
export function rollOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  edge: Edge,
  time: number
): TimelineOp[] {
  const group = sharing(ctx, ids, clipId, edge);
  const cuts = group.flatMap((p) => {
    const cut = cutAt(p, edge);
    return cut ? [{ p, ...cut }] : [];
  });
  if (!cuts.length) return [];
  const bounds = unbounded();
  for (const { left, right } of cuts) {
    const tail = edgeBounds(ctx, left, 'tail', true);
    const head = edgeBounds(ctx, right, 'head', true);
    narrow(bounds, tail.min, tail.max);
    narrow(bounds, head.min, head.max);
  }
  const delta = held(time - edgeTime(group[0].clip, edge), bounds);
  if (Math.abs(delta) <= EPSILON) return [];
  const named = new Set(
    leaders(
      ctx,
      cuts.map((c) => c.p)
    ).map((p) => p.clip.id)
  );
  return cuts
    .filter((c) => named.has(c.p.clip.id))
    .map(({ left, right }) => ({
      op: 'rollEdit' as const,
      leftClipId: left.id,
      rightClipId: right.id,
      delta,
    }));
}

/** Show a different part of the source in the same place. Dragging right brings earlier footage. */
export function slipOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  delta: number
): TimelineOp[] {
  const footage = sharing(ctx, ids, clipId, 'head').filter((p) => {
    const clip = p.clip;
    if (clip.kind !== 'media' || clip.freezeFrame || clip.speedKeyframes?.length) return false;
    return ctx.media.get(clip.mediaId)?.kind !== 'image';
  });
  if (!footage.length) return [];
  const first = footage[0].clip;
  // In timeline seconds of footage, per timeline second dragged.
  const direction = first.kind === 'media' && first.reverse ? 1 : -1;
  const bounds = unbounded();
  for (const { clip } of footage) {
    if (clip.kind !== 'media') continue;
    const length = ctx.media.get(clip.mediaId)?.duration ?? clip.sourceOut;
    narrow(bounds, -clip.sourceIn / clip.speed, (length - clip.sourceOut) / clip.speed);
  }
  const shift = held(direction * delta, bounds);
  if (Math.abs(shift) <= EPSILON) return [];
  return leaders(ctx, footage).flatMap(({ clip }) =>
    clip.kind === 'media'
      ? [{ op: 'slipClip' as const, clipId: clip.id, delta: shift * clip.speed }]
      : []
  );
}

/** Move a clip between its neighbours: the one before and the one after take up the difference. */
export function slideOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  delta: number
): TimelineOp[] {
  const group = sharing(ctx, ids, clipId, 'head');
  if (!group.length) return [];
  const bounds = unbounded();
  for (const p of group) {
    const { before, after } = slideNeighbours(p.track, p.clip);
    const others = p.track.clips.filter((c) => c.id !== p.clip.id);
    if (before) {
      const own = edgeBounds(ctx, before, 'tail', true);
      narrow(bounds, own.min, own.max);
    } else {
      const ends = others.filter((c) => c.timelineIn < p.clip.timelineIn).map(clipEnd);
      narrow(bounds, Math.min(0, Math.max(0, ...ends) - p.clip.timelineIn), Infinity);
    }
    if (after) {
      const own = edgeBounds(ctx, after, 'head', true);
      narrow(bounds, own.min, own.max);
    } else {
      const starts = others
        .filter((c) => c.timelineIn > p.clip.timelineIn)
        .map((c) => c.timelineIn);
      narrow(bounds, -Infinity, Math.max(0, Math.min(Infinity, ...starts) - clipEnd(p.clip)));
    }
  }
  const shift = held(delta, bounds);
  if (Math.abs(shift) <= EPSILON) return [];
  return leaders(ctx, group).map((p) => ({
    op: 'slideClip' as const,
    clipId: p.clip.id,
    delta: shift,
  }));
}

/** Clips the playhead is inside: the selected ones, else every one there, on tracks that are not locked. */
function underPlayhead(ctx: EditContext, selected: readonly string[], time: number): Placed[] {
  const margin = 0.5 / ctx.fps;
  const under = ctx.timeline.tracks
    .filter((t) => !t.locked)
    .flatMap((track) =>
      track.clips
        .filter((c) => c.timelineIn + margin < time && clipEnd(c) - margin > time)
        .map((clip) => ({ clip, track }))
    );
  const picked = under.filter((p) => selected.includes(p.clip.id));
  return picked.length ? picked : under;
}

/**
 * `[` and `]`: trim the start or end of each clip under the playhead to it; with `ripple` (Q and W), the first of them
 * is ripple-trimmed, and the others whose edge was where its was go with it. A linked clip not under the playhead
 * stays as it is.
 */
export function toPlayheadOps(
  ctx: EditContext,
  selected: readonly string[],
  time: number,
  edge: Edge,
  ripple: boolean
): TimelineOp[] {
  const picked = underPlayhead(ctx, selected, time);
  if (!picked.length) return [];
  const ids = picked.map((p) => p.clip.id);
  const ops = ripple
    ? rippleTrimOps(ctx, ids, ids[0], edge, time)
    : ids.flatMap((id) => trimOps(ctx, [id], id, edge, time));
  return apartFrom(ctx.timeline, ids, ops);
}
