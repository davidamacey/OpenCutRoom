import { describe, expect, it } from 'vitest';
import { paragraphs } from './paragraphs.js';
import type { MappedWord } from './transcriptMap.js';

function word(index: number, start: number, speaker?: string, mediaId = 'med_1'): MappedWord {
  return {
    index,
    segmentId: 'seg_1',
    indexInSegment: index,
    mediaId,
    word: { text: 'w', start, end: start + 0.2, speaker },
    placements: [{ start, end: start + 0.2 }],
    cut: false,
  };
}

describe('paragraphs', () => {
  it('breaks at a new voice, a long pause and a new recording', () => {
    const got = paragraphs([
      word(0, 0, 'A'),
      word(1, 0.3, 'A'),
      word(2, 0.6, 'B'),
      word(3, 10, 'B'),
      word(4, 10.3, 'B', 'med_2'),
    ]);
    expect(got.map((p) => p.words.map((w) => w.index))).toEqual([[0, 1], [2], [3], [4]]);
    expect(got.map((p) => [p.speaker, p.start])).toEqual([
      ['A', 0],
      ['B', 0.6],
      ['B', 10],
      ['B', 10.3],
    ]);
  });

  it('breaks a long run at a sentence end', () => {
    const run = Array.from({ length: 70 }, (_, i) => word(i, i * 0.3));
    run[44].word.text = 'end.';
    expect(paragraphs(run).map((p) => p.words.length)).toEqual([45, 25]);
  });
});
