import { describe, expect, it } from 'vitest';
import { findMatches } from './search.js';
import type { MappedWord } from './transcriptMap.js';

const words: MappedWord[] = 'The cat sat. The cat ran'.split(' ').map((text, index) => ({
  index,
  segmentId: 'seg_1',
  indexInSegment: index,
  mediaId: 'med_1',
  word: { text, start: index, end: index + 0.5 },
  placements: [],
  cut: false,
}));

describe('findMatches', () => {
  it('finds each place a phrase is said, without case or punctuation', () => {
    expect(findMatches(words, 'the CAT')).toEqual([
      { from: 0, to: 1 },
      { from: 3, to: 4 },
    ]);
    expect(findMatches(words, 'sat')).toEqual([{ from: 2, to: 2 }]);
  });

  it('finds nothing for an empty or unknown phrase', () => {
    expect(findMatches(words, '  ')).toEqual([]);
    expect(findMatches(words, 'dog')).toEqual([]);
  });
});
