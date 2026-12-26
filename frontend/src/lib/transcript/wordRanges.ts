// From words chosen in the transcript to the stretches of the timeline to remove.
import type { TimelineOp } from '@scarlet/timeline';
import type { MappedWord } from './transcriptMap.js';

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
 * In the cut's own transcript the words are in playing order, so the passage is one stretch, pauses included; where
 * overlapping voices are listed a track at a time the list steps back, and each side of the step is its own stretch.
 * In a recording's transcript the same words can play in several clips, so each clip's part is its own stretch.
 */
export function selectionCuts(
  words: readonly MappedWord[],
  a: number,
  b: number,
  view: 'cut' | 'source'
): TimeRange[] {
  const [from, to] = a <= b ? [a, b] : [b, a];
  const chosen = words.slice(from, to + 1);
  return merged(view === 'cut' ? playingRuns(chosen) : clipStretches(chosen));
}

/** One stretch per run of words that only go forward in time. */
function playingRuns(words: readonly MappedWord[]): TimeRange[] {
  const runs: TimeRange[] = [];
  let previous = Infinity;
  for (const { start, end } of words.flatMap((w) => w.placements)) {
    if (start < previous) runs.push({ start, end });
    else runs.at(-1)!.end = Math.max(runs.at(-1)!.end, end);
    previous = start;
  }
  return runs;
}

/** One stretch per clip the words play in. */
function clipStretches(words: readonly MappedWord[]): TimeRange[] {
  const clips = new Map<string | undefined, TimeRange>();
  for (const word of words) {
    for (const { clipId, start, end } of word.placements) {
      const known = clips.get(clipId);
      clips.set(clipId, {
        start: Math.min(start, known?.start ?? start),
        end: Math.max(end, known?.end ?? end),
      });
    }
  }
  return [...clips.values()];
}

/** In timeline order, stretches that overlap or touch joined. */
function merged(ranges: readonly TimeRange[]): TimeRange[] {
  const out: TimeRange[] = [];
  for (const range of [...ranges].sort((x, y) => x.start - y.start)) {
    const last = out.at(-1);
    if (last && range.start <= last.end + TOUCHING_S) last.end = Math.max(last.end, range.end);
    else out.push({ ...range });
  }
  return out;
}

/** Ripple removals, latest first, so each one's times still hold when it is applied. */
export function rippleOps(ranges: readonly TimeRange[]): TimelineOp[] {
  return [...ranges]
    .sort((a, b) => b.start - a.start)
    .map(({ start, end }) => ({ op: 'rippleDelete', start, end }));
}

/** The words in quotes, shortened in the middle, to name an edit by in the history. */
export function quoteWords(words: readonly MappedWord[]): string {
  const said = words.map((w) => w.word.text);
  const short =
    said.length > QUOTE_WORDS
      ? [...said.slice(0, 4), '…', ...said.slice(-3)].join(' ')
      : said.join(' ');
  return `“${short}”`;
}

/** The name of the edit that takes the words from `a` to `b` out. */
export function cutDescription(words: readonly MappedWord[], a: number, b: number): string {
  const [from, to] = a <= b ? [a, b] : [b, a];
  return `Cut ${quoteWords(words.slice(from, to + 1))}`;
}

/** The words placed at their own times in the recording, to follow the source monitor's clock instead of the cut's. */
export function atSourceTimes(words: readonly MappedWord[]): MappedWord[] {
  return words.map((w) => ({ ...w, placements: [{ start: w.word.start, end: w.word.end }] }));
}
