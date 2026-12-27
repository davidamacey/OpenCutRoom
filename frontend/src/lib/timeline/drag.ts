// A pointer drag on a clip, turned into the ops of the tool in hand.
import {
  clipDuration,
  clipEnd,
  findClipLocation,
  snapToFrame,
  type TimelineOp,
} from '@scarlet/timeline';
import { moveOps, type TrackTarget } from './edits';
import { apartFrom } from './linked';
import { snapClipMove, snapToEdge } from './snap';
import { rippleTrimOps, rollOps, slideOps, slipOps, trimOps, type EditContext } from './trim';

/** The blade cuts where it is clicked; the others drag. */
export type Tool = 'select' | 'blade' | 'ripple' | 'roll' | 'slip' | 'slide';
/** Where on the clip the drag began. */
export type Zone = 'head' | 'body' | 'tail';

export interface Gesture {
  tool: Tool;
  zone: Zone;
  clipId: string;
  /** The clips dragged along: the selection. */
  ids: string[];
}

export interface Drop {
  /** Seconds the pointer travelled. */
  delta: number;
  /** Another track the pointer is over. */
  target: TrackTarget | null;
}

export interface Snapping {
  points: readonly number[];
  pps: number;
  /** Beats of the music, which give way to `points`. */
  beats?: readonly number[];
}

export interface DragResult {
  ops: TimelineOp[];
  snapLine: number | null;
  /** What the edit is called in the project's history. */
  label: string;
}

/**
 * The ops of a drag, as the engine's own edits: rippleTrim, rollEdit, slipClip and slideClip, a trim as an updateClip
 * and a move as moveClip. A linked clip left out of the selection stays where it is (`apartFrom`).
 */
export function dragOps(
  ctx: EditContext,
  gesture: Gesture,
  drop: Drop,
  snapping: Snapping | null
): DragResult {
  const result = toolOps(ctx, gesture, drop, snapping);
  return { ...result, ops: apartFrom(ctx.timeline, gesture.ids, result.ops) };
}

function toolOps(
  ctx: EditContext,
  gesture: Gesture,
  drop: Drop,
  snapping: Snapping | null
): DragResult {
  const { tool, zone, clipId, ids } = gesture;
  const clip = findClipLocation(ctx.timeline, clipId)?.clip;
  if (!clip) return { ops: [], snapLine: null, label: '' };
  const frames = (seconds: number) => snapToFrame(seconds, ctx.fps);

  if (zone !== 'body') {
    const time = (zone === 'head' ? clip.timelineIn : clipEnd(clip)) + drop.delta;
    const snapped = snapping
      ? snapToEdge(time, snapping.points, snapping.pps, snapping.beats)
      : null;
    const at = snapped?.snapped ? snapped.value : frames(time);
    const [edit, label] =
      tool === 'ripple'
        ? [rippleTrimOps, 'Ripple trim']
        : tool === 'roll'
          ? [rollOps, 'Roll an edit']
          : [trimOps, 'Trim a clip'];
    return {
      ops: edit(ctx, ids, clipId, zone, at),
      snapLine: snapped?.snapLine ?? null,
      label,
    };
  }

  if (tool === 'slip') {
    return {
      ops: slipOps(ctx, ids, clipId, frames(drop.delta)),
      snapLine: null,
      label: 'Slip a clip',
    };
  }

  const start = clip.timelineIn + drop.delta;
  const snapped = snapping
    ? snapClipMove(start, clipDuration(clip), snapping.points, snapping.pps, snapping.beats)
    : null;
  // A clip that is not dragged along the track keeps its time exactly.
  const to = snapped?.snapped ? snapped.value : drop.delta === 0 ? clip.timelineIn : frames(start);
  const delta = to - clip.timelineIn;
  const snapLine = snapped?.snapLine ?? null;
  if (tool === 'slide') {
    return { ops: slideOps(ctx, ids, clipId, delta), snapLine, label: 'Slide a clip' };
  }
  return {
    ops: moveOps(ctx.timeline, ids, clipId, delta, drop.target),
    snapLine,
    label: ids.length > 1 ? `Move ${ids.length} clips` : 'Move a clip',
  };
}
