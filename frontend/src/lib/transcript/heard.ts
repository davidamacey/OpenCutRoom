// The cut's words as they read. `cutWords` puts them in playing order, so where two tracks speak at once their words
// alternate one by one; here each voice keeps its sentences together, one track after the other.
import type { MappedWord } from './transcriptMap.js';

export type HeardWord = MappedWord & {
  /** The track the word is on, only where the speech of another track overlaps it. */
  overlapTrack?: string;
};

/** Rounding in clip times must not make clips that only touch overlap. */
const EPSILON_S = 1e-6;

interface Speech {
  trackId: string;
  start: number;
  end: number;
  words: HeardWord[];
}

/** The words of each clip that speaks, as one stretch of speech, in order of their first word. */
function speeches(words: readonly MappedWord[]): Speech[] {
  const byClip = new Map<string, Speech>();
  for (const word of words) {
    const [{ clipId = '', trackId = '', start, end }] = word.placements;
    const speech = byClip.get(clipId);
    if (!speech) byClip.set(clipId, { trackId, start, end, words: [word] });
    else {
      speech.end = Math.max(speech.end, end);
      speech.words.push(word);
    }
  }
  return [...byClip.values()];
}

/** `words` read from what plays inside the video's compound clips, on the clips and tracks of the video itself. */
export function onOuterClips<W extends MappedWord>(
  words: readonly W[],
  outer: (id: string) => string
): W[] {
  return words.map((word) => ({
    ...word,
    placements: word.placements.map((p) => ({
      ...p,
      ...(p.clipId && { clipId: outer(p.clipId) }),
      ...(p.trackId && { trackId: outer(p.trackId) }),
    })),
  }));
}

/** One run of overlapping speech: a track at a time, the one that speaks first leading. */
function byTrack(run: readonly Speech[]): HeardWord[] {
  const tracks = [...new Set(run.map((s) => s.trackId))];
  if (tracks.length < 2) return run.flatMap((s) => s.words);
  return tracks.flatMap((trackId) =>
    run
      .filter((s) => s.trackId === trackId)
      .flatMap((s) => s.words.map((w) => ({ ...w, overlapTrack: trackId })))
  );
}

/** `words` as `cutWords` gives them (one placement each, in playing order), regrouped and numbered anew. */
export function groupByTrack(words: readonly MappedWord[]): HeardWord[] {
  const runs: Speech[][] = [];
  let until = -Infinity;
  for (const speech of speeches(words)) {
    if (speech.start >= until - EPSILON_S) runs.push([speech]);
    else runs.at(-1)!.push(speech);
    until = Math.max(until, speech.end);
  }
  return runs.flatMap(byTrack).map((word, index) => ({ ...word, index }));
}
