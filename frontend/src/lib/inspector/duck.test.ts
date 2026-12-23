import { applyOps, Timeline, Transcript, type MediaClip } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { duckOps, speechRanges } from './duck';

const tl = Timeline.parse(
  timeline([
    track('v1', 'video', [media('talk', 0, 10, 30)]),
    track('a1', 'audio', [media('song', 0, 0, 20, { mediaId: 'm2' })]),
  ])
);

const transcript = (mediaId: string, words: [number, number][]) =>
  Transcript.parse({
    id: `t_${mediaId}`,
    mediaId,
    provider: 'test',
    createdAt: '2026-01-01T00:00:00Z',
    segments: [
      {
        id: 's',
        start: 0,
        end: 99,
        text: 'x',
        words: words.map(([start, end]) => ({ text: 'w', start, end })),
      },
    ],
  });

const speech = transcript('m1', [
  [12, 13],
  [14, 15],
  [22, 23],
]);
const lyrics = transcript('m2', [[0, 20]]);

describe('duck under speech', () => {
  it('places speech on the cut, joins short pauses and ignores the clip’s own words', () => {
    expect(speechRanges(tl, [speech, lyrics], 'm2')).toEqual([
      { start: 2, end: 5 },
      { start: 12, end: 13 },
    ]);
  });

  it('dips the clip under each stretch of speech', () => {
    const ranges = speechRanges(tl, [speech], 'm2');
    const ducked = applyOps(tl, duckOps(tl, 'song', ranges, -200)!);
    expect(duckOps(ducked, 'song', ranges, -200)).toEqual([]);
    const clip = ducked.tracks[1]!.clips[0] as MediaClip;
    expect(clip.volumeKeyframes!.map((k) => [Number(k.time.toFixed(2)), k.db])).toEqual([
      [1.7, 0],
      [2, -60],
      [5, -60],
      [5.8, 0],
      [11.7, 0],
      [12, -60],
      [13, -60],
      [13.8, 0],
    ]);
  });

  it('leaves the clip alone when nothing is said over it', () => {
    expect(duckOps(tl, 'song', [], -18)).toBeNull();
    expect(duckOps(tl, 'gone', [{ start: 1, end: 2 }], -18)).toBeNull();
  });
});
