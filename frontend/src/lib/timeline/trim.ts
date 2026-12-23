// Trim math (trim, ripple, roll, slip, slide) as engine ops. Times are timeline seconds.
import {
  clipDuration,
  clipEnd,
  findClipLocation,
  trimHead,
  trimTail,
  type Clip,
  type MediaAsset,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import { EPSILON } from './overlap';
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

/** `clip` with one edge at `time`, shorter or longer. Lengthening needs room (see `handles`). */
export function withEdge(clip: Clip, edge: Edge, time: number, media: EditContext['media']): Clip {
  const current = edge === 'head' ? clip.timelineIn : clipEnd(clip);
  const grow = edge === 'head' ? current - time : time - current;
  if (grow <= 0) return edge === 'head' ? trimHead(clip, time) : trimTail(clip, time);
  if (clip.kind !== 'media') {
    return edge === 'head' ? { ...clip, timelineIn: time } : { ...clip, timelineOut: time };
  }
  const source = grow * clip.speed;
  // A still or a held frame only has a length, kept as its source out.
  const lengthOnly = clip.freezeFrame || media.get(clip.mediaId)?.kind === 'image';
  // Reversed footage plays its source out first.
  const takesIn = !lengthOnly && (edge === 'head') !== !!clip.reverse;
  const next = {
    ...clip,
    ...(takesIn
      ? { sourceIn: Math.max(0, clip.sourceIn - source) }
      : { sourceOut: clip.sourceOut + source }),
  };
  if (edge === 'tail') return next;
  return {
    ...next,
    timelineIn: time,
    // Keyframes count from the clip's start, which moved.
    ...(clip.keyframes && {
      keyframes: clip.keyframes.map((k) => ({ ...k, time: k.time + grow })),
    }),
    ...(clip.volumeKeyframes && {
      volumeKeyframes: clip.volumeKeyframes.map((k) => ({ ...k, time: k.time + grow })),
    }),
  };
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

/** The clip that starts where `p` ends, or ends where it starts. */
function neighbour(ctx: EditContext, p: Placed, edge: Edge): Clip | undefined {
  const at = edgeTime(p.clip, edge);
  const other: Edge = edge === 'head' ? 'tail' : 'head';
  return p.track.clips.find(
    (c) => c.id !== p.clip.id && Math.abs(edgeTime(c, other) - at) <= 0.5 / ctx.fps
  );
}

/** Offsets of a head or tail that keep the clip at least a frame long and inside its source. */
function edgeBounds(ctx: EditContext, clip: Clip, edge: Edge): Bounds {
  const shortest = Math.max(0, clipDuration(clip) - 1 / ctx.fps);
  const room = handles(clip, ctx.media)[edge];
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

/** Tracks a gap opened at `at` moves: all but those with other clips playing across it, such as a music bed. */
function rippled(ctx: EditContext, at: number, own: ReadonlySet<string>): string[] {
  return ctx.timeline.tracks
    .filter(
      (t) =>
        t.clips.some((c) => own.has(c.id)) ||
        !t.clips.some((c) => c.timelineIn < at - EPSILON && clipEnd(c) > at + EPSILON)
    )
    .map((t) => t.id);
}

/** Trim one edge and move everything after it, so no gap or overlap is left. */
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
    const own = edgeBounds(ctx, p.clip, edge);
    narrow(bounds, own.min, own.max);
  }
  const at = edgeTime(group[0].clip, edge);
  const delta = held(time - at, bounds);
  if (Math.abs(delta) <= EPSILON) return [];
  const grow = edge === 'head' ? -delta : delta;
  if (grow < 0) {
    const [start, end] = edge === 'head' ? [at, at + delta] : [at + delta, at];
    return [{ op: 'rippleDelete', start, end }];
  }
  const own = new Set(group.map((p) => p.clip.id));
  const gap: TimelineOp = {
    op: 'rippleInsertGap',
    at,
    duration: grow,
    trackIds: rippled(ctx, at, own),
  };
  const grown = group.flatMap((p) => {
    if (edge === 'tail') return updateOps(p.clip, withEdge(p.clip, 'tail', at + grow, ctx.media));
    // The gap pushed the clip later; its head now reaches back to where it was.
    const shifted = { ...p.clip, timelineIn: p.clip.timelineIn + grow } as Clip;
    if (shifted.kind !== 'media') shifted.timelineOut += grow;
    return updateOps(shifted, withEdge(shifted, 'head', at, ctx.media));
  });
  return [gap, ...grown];
}

/** Move the cut between a clip and the one touching it: one gets longer by what the other loses. */
export function rollOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  edge: Edge,
  time: number
): TimelineOp[] {
  const group = sharing(ctx, ids, clipId, edge);
  const cuts = group.flatMap((p) => {
    const other = neighbour(ctx, p, edge);
    if (!other) return [];
    return [edge === 'tail' ? { left: p.clip, right: other } : { left: other, right: p.clip }];
  });
  if (!cuts.length) return [];
  const bounds = unbounded();
  for (const { left, right } of cuts) {
    const tail = edgeBounds(ctx, left, 'tail');
    const head = edgeBounds(ctx, right, 'head');
    narrow(bounds, tail.min, tail.max);
    narrow(bounds, head.min, head.max);
  }
  const delta = held(time - edgeTime(group[0].clip, edge), bounds);
  return cuts.flatMap(({ left, right }) => [
    ...updateOps(left, withEdge(left, 'tail', clipEnd(left) + delta, ctx.media)),
    ...updateOps(right, withEdge(right, 'head', right.timelineIn + delta, ctx.media)),
  ]);
}

/** Show a different part of the source in the same place. Dragging right brings earlier footage. */
export function slipOps(
  ctx: EditContext,
  ids: string[],
  clipId: string,
  delta: number
): TimelineOp[] {
  const footage = sharing(ctx, ids, clipId, 'head').flatMap((p) => {
    const clip = p.clip;
    if (clip.kind !== 'media' || clip.freezeFrame || clip.speedKeyframes?.length) return [];
    const kind = ctx.media.get(clip.mediaId)?.kind;
    return kind === 'image' ? [] : [clip];
  });
  if (!footage.length) return [];
  // In source seconds, per timeline second dragged.
  const direction = footage[0].reverse ? 1 : -1;
  const bounds = unbounded();
  for (const clip of footage) {
    const length = ctx.media.get(clip.mediaId)?.duration ?? clip.sourceOut;
    const room = { min: -clip.sourceIn / clip.speed, max: (length - clip.sourceOut) / clip.speed };
    narrow(bounds, room.min, room.max);
  }
  const shift = held(direction * delta, bounds);
  return footage.flatMap((clip) =>
    updateOps(clip, {
      ...clip,
      sourceIn: Math.max(0, clip.sourceIn + shift * clip.speed),
      sourceOut: clip.sourceOut + shift * clip.speed,
    })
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
  const moves = group.map((p) => {
    const before = neighbour(ctx, p, 'head');
    const after = neighbour(ctx, p, 'tail');
    const others = p.track.clips.filter((c) => c.id !== p.clip.id);
    if (before) {
      const own = edgeBounds(ctx, before, 'tail');
      narrow(bounds, own.min, own.max);
    } else {
      const ends = others.filter((c) => c.timelineIn < p.clip.timelineIn).map(clipEnd);
      narrow(bounds, Math.min(0, Math.max(0, ...ends) - p.clip.timelineIn), Infinity);
    }
    if (after) {
      const own = edgeBounds(ctx, after, 'head');
      narrow(bounds, own.min, own.max);
    } else {
      const starts = others
        .filter((c) => c.timelineIn > p.clip.timelineIn)
        .map((c) => c.timelineIn);
      narrow(bounds, -Infinity, Math.max(0, Math.min(Infinity, ...starts) - clipEnd(p.clip)));
    }
    return { clip: p.clip, before, after };
  });
  const shift = held(delta, bounds);
  if (Math.abs(shift) <= EPSILON) return [];
  return moves.flatMap(({ clip, before, after }) => [
    ...(before
      ? updateOps(before, withEdge(before, 'tail', clipEnd(before) + shift, ctx.media))
      : []),
    ...(after
      ? updateOps(after, withEdge(after, 'head', after.timelineIn + shift, ctx.media))
      : []),
    { op: 'moveClip' as const, clipId: clip.id, timelineIn: clip.timelineIn + shift },
  ]);
}
