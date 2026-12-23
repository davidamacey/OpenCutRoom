// Before and After of one review row: which two versions play, and which stretch of each. Nothing is rendered ahead;
// the player streams the chosen version on demand (contracts/scarlet.md §3.5).
import type { WorkspaceEditItem } from '@scarlet/shared';
import {
  makeTimeMap,
  timelineDuration,
  type Change,
  type TimeMap,
  type TimeRange,
  type Timeline,
} from '@scarlet/timeline';
import { editPlaybackRange } from '#lib/scarlet/editPlaybackRange.js';

export type Side = 'before' | 'after';
type ChangeVersions = Pick<Change, 'fromVersion' | 'toVersion' | 'appliedOnto'>;

/** A change that is not in the video yet: it plays on its own two versions, not the head. */
const waiting = (item: WorkspaceEditItem) =>
  item.itemType === 'pending_change' || item.itemType === 'staged_call';

/** Whether the change record has to be read to know the versions. */
export const needsChange = (item: WorkspaceEditItem): boolean =>
  waiting(item) || item.beforeVersion === undefined;

export function compareVersions(
  item: WorkspaceEditItem,
  head: string,
  change?: ChangeVersions
): Record<Side, string> | null {
  // A change that is still waiting was never applied onto anything.
  const onto = waiting(item) ? undefined : change?.appliedOnto;
  const before = item.beforeVersion ?? onto ?? change?.fromVersion;
  const after = waiting(item) ? change?.toVersion : head;
  return before && after ? { before, after } : null;
}

const point = (time: number): TimeRange => ({ start: time, end: time });

/**
 * `time` on the other version. The engine's map answers null for footage that version doesn't have (an added clip, a
 * cut passage); the same clock time is then the nearest thing to show.
 */
function onOther(map: TimeMap, time: number, side: 'left' | 'right'): number {
  return map(time, side) ?? map(time, side === 'left' ? 'right' : 'left') ?? time;
}

function mapped(from: Timeline, to: Timeline, range: TimeRange): TimeRange {
  const map = makeTimeMap(from, to);
  const start = onOther(map, range.start, 'right');
  return { start, end: Math.max(start, onOther(map, range.end, 'left')) };
}

/** The stretch of one side to play, with the lead-in and tail a cut is heard with. */
export function compareRange(
  item: WorkspaceEditItem,
  side: Side,
  before: Timeline,
  after: Timeline
): TimeRange {
  const at = item.at ?? item.range?.start ?? 0;
  let base: TimeRange;
  if (item.itemType === 'staged_call' && item.removed) {
    // The call's footage is on the clock before the cut.
    base =
      side === 'before'
        ? item.removed
        : point(onOther(makeTimeMap(before, after), item.removed.start, 'left'));
  } else if (item.removed) {
    base = side === 'before' ? item.removed : point(at);
  } else {
    const range = item.range ?? point(at);
    base = side === 'after' ? range : mapped(after, before, range);
  }
  const duration = timelineDuration(side === 'before' ? before : after);
  const clamp = (t: number) => Math.min(duration, Math.max(0, t));
  return editPlaybackRange({ start: clamp(base.start), end: clamp(base.end) }, duration);
}
