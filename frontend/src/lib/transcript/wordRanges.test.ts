import { describe, expect, it } from 'vitest';
import type { MappedWord } from './transcriptMap.js';
import { cutDescription, rippleOps, selectionCuts } from './wordRanges.js';

function word(index: number, text: string, ...placements: [string, number, number][]): MappedWord {
  return {
    index,
    segmentId: 'seg_1',
    indexInSegment: index,
    mediaId: 'med_1',
    word: { text, start: index, end: index + 0.5 },
    placements: placements.map(([clipId, start, end]) => ({ clipId, start, end })),
    cut: !placements.length,
  };
}

describe('selectionCuts', () => {
  const words = [
    word(0, 'so', ['a', 0, 0.5]),
    word(1, 'um', ['a', 1, 1.5]),
    word(2, 'yes', ['b', 4, 4.5]),
  ];

  it('cuts one stretch of the cut, pauses included, in either direction', () => {
    expect(selectionCuts(words, 2, 0, 'cut')).toEqual([{ start: 0, end: 4.5 }]);
  });

  it('cuts each clip of a source selection apart', () => {
    expect(selectionCuts(words, 0, 2, 'source')).toEqual([
      { start: 0, end: 1.5 },
      { start: 4, end: 4.5 },
    ]);
  });

  it('cuts every place a source word plays and joins stretches that touch', () => {
    const twice = [word(0, 'hi', ['a', 2, 3], ['b', 3, 4]), word(1, 'gone')];
    expect(selectionCuts(twice, 0, 1, 'source')).toEqual([{ start: 2, end: 4 }]);
  });

  it('has nothing to cut in words the video no longer plays', () => {
    expect(selectionCuts([word(0, 'gone')], 0, 0, 'source')).toEqual([]);
  });
});

describe('rippleOps', () => {
  it('removes later stretches first so earlier times hold', () => {
    expect(
      rippleOps([
        { start: 1, end: 2 },
        { start: 5, end: 6 },
      ])
    ).toEqual([
      { op: 'rippleDelete', start: 5, end: 6 },
      { op: 'rippleDelete', start: 1, end: 2 },
    ]);
  });
});

describe('cutDescription', () => {
  it('quotes the words and shortens a long passage', () => {
    const words = 'one two three four five six seven eight nine ten'
      .split(' ')
      .map((text, i) => word(i, text));
    expect(cutDescription(words, 0, 1)).toBe('Cut “one two”');
    expect(cutDescription(words, 9, 0)).toBe('Cut “one two three four … eight nine ten”');
  });
});
