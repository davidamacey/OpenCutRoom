// "Cut these": the editor's own removal, made like any timeline edit, through the timeline's one edit queue.
import type { Timeline } from '@scarlet/timeline';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';
import type { WordSpan } from './search.js';
import type { MappedWord } from './transcriptMap.js';
import { cutDescription, rippleOps, selectionCuts, type TimeRange } from './wordRanges.js';

/** Far under a frame: what the same edits computed twice may differ by. */
const SAME_S = 0.001;

const sameRanges = (a: readonly TimeRange[], b: readonly TimeRange[]) =>
  a.length === b.length &&
  a.every((r, i) => Math.abs(r.start - b[i].start) < SAME_S && Math.abs(r.end - b[i].end) < SAME_S);

/**
 * Queue the removal of the words at `span` of the list `wordsOn` gives for a timeline, chosen on the `shown` one. The
 * cut is a set of times, so it is saved only if the same words are still at them when its turn comes: an edit before
 * it may have been refused. Null when it cannot be made at all (the controller has said why).
 */
export function queueCut(
  controller: Pick<TimelineController, 'edit'>,
  wordsOn: (timeline: Timeline) => readonly MappedWord[],
  shown: Timeline,
  span: WordSpan,
  view: 'cut' | 'source'
): Promise<boolean> | null {
  const cutOn = (timeline: Timeline) => {
    const words = wordsOn(timeline);
    return {
      ranges: selectionCuts(words, span.from, span.to, view),
      description: cutDescription(words, span.from, span.to),
    };
  };
  const chosen = cutOn(shown);
  return controller.edit(rippleOps(chosen.ranges), chosen.description, (saved) => {
    const now = cutOn(saved);
    return now.description === chosen.description && sameRanges(now.ranges, chosen.ranges);
  });
}
