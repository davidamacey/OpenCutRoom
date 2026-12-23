import { applyOps, clipEnd, type Track } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { findGaps, resolveOverlaps } from './overlap';
import { media, timeline, track } from './testFixtures';

/** The track after a clip is placed at [start, end): what the resolving ops leave of the others. */
function place(start: number, end: number): [string, number, number, number][] {
  const tl = timeline([track('v1', 'video', [media('a', 2, 10, 14)])]);
  const ops = resolveOverlaps(tl.tracks[0], { start, end }, new Set());
  const after = ops.length ? applyOps(tl, ops) : tl;
  return after.tracks[0].clips.map((c) => [
    c.id === 'a' ? 'a' : 'new',
    c.timelineIn,
    clipEnd(c),
    c.kind === 'media' ? c.sourceIn : 0,
  ]);
}

describe('resolveOverlaps', () => {
  it('leaves a clip it does not meet', () => {
    expect(place(6, 8)).toEqual([['a', 2, 6, 10]]);
  });

  it('removes a clip it covers', () => {
    expect(place(1, 7)).toEqual([]);
  });

  it('trims the start of a clip it covers the start of', () => {
    expect(place(1, 3)).toEqual([['a', 3, 6, 11]]);
  });

  it('trims the end of a clip it covers the end of', () => {
    expect(place(5, 9)).toEqual([['a', 2, 5, 10]]);
  });

  it('splits a clip it lands inside', () => {
    expect(place(3, 4)).toEqual([
      ['a', 2, 3, 10],
      ['new', 4, 6, 12],
    ]);
  });

  it('ignores the clips being moved', () => {
    const t: Track = track('v1', 'video', [media('a', 2, 10, 14)]);
    expect(resolveOverlaps(t, { start: 0, end: 9 }, new Set(['a']))).toEqual([]);
  });
});

describe('findGaps', () => {
  it('finds the gap before the first clip and between clips', () => {
    const t = track('v1', 'video', [media('a', 1, 0, 2), media('b', 5, 0, 1)]);
    expect(findGaps(t)).toEqual([
      { start: 0, end: 1 },
      { start: 3, end: 5 },
    ]);
  });

  it('finds none on an empty or unbroken track', () => {
    expect(findGaps(track('v1', 'video'))).toEqual([]);
    expect(findGaps(track('v1', 'video', [media('a', 0, 0, 2), media('b', 2, 0, 1)]))).toEqual([]);
  });
});
