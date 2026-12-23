// Phrase search over the words on screen, with the matcher the engine's own transcript search uses.
import { indexTranscriptWords } from '@scarlet/shared';
import type { MappedWord } from './transcriptMap.js';

export interface WordSpan {
  from: number;
  /** Inclusive. */
  to: number;
}

export function findMatches(words: readonly MappedWord[], query: string): WordSpan[] {
  if (!query.trim()) return [];
  return indexTranscriptWords(words.map((w) => w.word))(query, 0).map((match) => {
    let to = match.wordIndex;
    while (to < words.length - 1 && words[to].word.end !== match.end) to++;
    return { from: match.wordIndex, to };
  });
}
