// Adjustment clips: a clip with effects and no picture of its own, drawn over everything under it for its length.
import {
  clipEnd,
  newId,
  type AdjustmentClip,
  type TimeRange,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { trackAbove } from './edits';

/** Seconds one covers when neither a range nor a clip says. */
export const DEFAULT_S = 5;

/** Where the last picture ends; an adjustment clip shows nothing past it and would only make the video longer. */
const pictureEnd = (timeline: Timeline): number =>
  Math.max(0, ...pictures(timeline).map((c) => clipEnd(c)));

const pictures = (timeline: Timeline) =>
  timeline.tracks
    .filter((t) => t.kind === 'video')
    .flatMap((t) => t.clips.filter((c) => c.kind !== 'adjustment'));

/** The ones that change the video. */
export const shownAdjustments = (timeline: Timeline): AdjustmentClip[] =>
  timeline.tracks
    .filter((t) => t.kind === 'video' && !t.hidden)
    .flatMap((t) => t.clips)
    .filter((c) => c.kind === 'adjustment')
    .filter((c) => c.enabled && c.opacity > 0 && c.effects.some((e) => e.enabled));

/** What a new one covers: the marked range, else the selected pictures, else a few seconds from the playhead. */
export function adjustSpan(
  timeline: Timeline,
  at: { range: TimeRange | null; selected: readonly string[]; playhead: number; fps: number }
): TimeRange | null {
  const picked = pictures(timeline).filter((c) => at.selected.includes(c.id));
  const wanted =
    at.range ??
    (picked.length
      ? {
          start: Math.min(...picked.map((c) => c.timelineIn)),
          end: Math.max(...picked.map((c) => clipEnd(c))),
        }
      : { start: at.playhead, end: at.playhead + DEFAULT_S });
  const end = Math.min(wanted.end, pictureEnd(timeline));
  return end - wanted.start >= 0.5 / at.fps ? { start: wanted.start, end } : null;
}

export function adjustOps(
  timeline: Timeline,
  { start, end }: TimeRange
): { ops: TimelineOp[]; clipId: string } {
  const { track, ops } = trackAbove(timeline, { start, end });
  const clip: AdjustmentClip = {
    kind: 'adjustment',
    id: newId('clip'),
    timelineIn: start,
    timelineOut: end,
    effects: [],
    opacity: 1,
    enabled: true,
  };
  return {
    ops: [...ops, { op: 'overwriteClip', trackId: track.id, clip }],
    clipId: clip.id,
  };
}
