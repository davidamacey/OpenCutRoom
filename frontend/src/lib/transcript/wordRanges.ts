// From words chosen in the transcript to the stretches of the timeline to remove.
import type { TimelineOp } from '@scarlet/timeline';
import { selectionRange, type MappedWord } from './transcriptMap.js';

export interface TimeRange {
  start: number;
  end: number;
}

/** Stretches closer than this are one cut: a gap shorter than a frame cannot be kept. */
const TOUCHING_S = 0.04;
const QUOTE_WORDS = 7;

/**
 * The stretches to remove for the words from `a` to `b` (inclusive, either order).
 *
 * In the cut's own transcript the words are in playing order, so the passage is one stretch, pauses included. In a
 * recording's transcript the same words can play in several clips, so each clip's part is its own stretch.
 */
export function selectionCuts(
  words: readonly MappedWord[],
  a: number,
  b: number,
  view: 'cut' | 'source'
): TimeRange[] {
  const [from, to] = a <= b ? [a, b] : [b, a];
  if (view === 'cut') {
    const range = selectionRange([...words], from, to);
    return range ? [range] : [];
  }
  const clips = new Map<string | undefined, TimeRange>();
  for (const word of words.slice(from, to + 1)) {
    for (const { clipId, start, end } of word.placements) {
      const known = clips.get(clipId);
      clips.set(clipId, {
        start: Math.min(start, known?.start ?? start),
        end: Math.max(end, known?.end ?? end),
      });
    }
  }
  const merged: TimeRange[] = [];
  for (const range of [...clips.values()].sort((x, y) => x.start - y.start)) {
    const last = merged.at(-1);
    if (last && range.start <= last.end + TOUCHING_S) last.end = Math.max(last.end, range.end);
    else merged.push({ ...range });
  }
  return merged;
}

/** Ripple removals, latest first, so each one's times still hold when it is applied. */
export function rippleOps(ranges: readonly TimeRange[]): TimelineOp[] {
  return [...ranges]
    .sort((a, b) => b.start - a.start)
    .map(({ start, end }) => ({ op: 'rippleDelete', start, end }));
}

/** The edit's name in the history: the words it takes out, shortened in the middle. */
export function cutDescription(words: readonly MappedWord[], a: number, b: number): string {
  const [from, to] = a <= b ? [a, b] : [b, a];
  const said = words.slice(from, to + 1).map((w) => w.word.text);
  const short =
    said.length > QUOTE_WORDS
      ? [...said.slice(0, 4), '…', ...said.slice(-3)].join(' ')
      : said.join(' ');
  return `Cut “${short}”`;
}

/** The words placed at their own times in the recording, to follow the source monitor's clock instead of the cut's. */
export function atSourceTimes(words: readonly MappedWord[]): MappedWord[] {
  return words.map((w) => ({ ...w, placements: [{ start: w.word.start, end: w.word.end }] }));
}
