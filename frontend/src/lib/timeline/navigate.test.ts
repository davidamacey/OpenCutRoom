import { describe, expect, it } from 'vitest';
import { clipAtPlayhead, editPoints, timeBeside } from './navigate';
import { caption, media, timeline, track, FPS } from './testFixtures';

const tl = timeline([
  track('v1', 'video', [media('a', 0, 0, 4), media('b', 6, 0, 2)]),
  track('v2', 'video', [media('top', 1, 0, 2)]),
  track('a1', 'audio', [media('s', 0, 0, 10)]),
  track('c1', 'caption', [caption('c', 2.5, 5)]),
]);

describe('edit points', () => {
  it('are zero and every picture and sound edge, not the captions', () => {
    expect(editPoints(tl)).toEqual([0, 1, 3, 4, 6, 8, 10]);
  });

  it('steps to the next and previous one, off the frame the playhead is on', () => {
    const points = editPoints(tl);
    expect(timeBeside(points, 3, FPS, 1)).toBe(4);
    expect(timeBeside(points, 3, FPS, -1)).toBe(1);
    expect(timeBeside(points, 3.5, FPS, -1)).toBe(3);
    expect(timeBeside(points, 10, FPS, 1)).toBeUndefined();
  });
});

describe('clipAtPlayhead', () => {
  it('takes a selected clip first, else the top picture, else the sound', () => {
    expect(clipAtPlayhead(tl, ['a'], 2, FPS)?.id).toBe('a');
    expect(clipAtPlayhead(tl, [], 2, FPS)?.id).toBe('top');
    expect(clipAtPlayhead(tl, ['b'], 2, FPS)?.id).toBe('top');
    expect(clipAtPlayhead(tl, [], 5, FPS)?.id).toBe('s');
    expect(clipAtPlayhead(tl, [], 11, FPS)).toBeUndefined();
  });

  it('takes a clip from its first frame and not on the frame after its last', () => {
    expect(clipAtPlayhead(tl, [], 6, FPS)?.id).toBe('b');
    expect(clipAtPlayhead(tl, [], 3, FPS)?.id).toBe('a');
  });

  it('passes over a hidden picture track', () => {
    const hidden = timeline([
      track('v1', 'video', [media('a', 0, 0, 4)]),
      { ...track('v2', 'video', [media('top', 0, 0, 4)]), hidden: true },
    ]);
    expect(clipAtPlayhead(hidden, [], 1, FPS)?.id).toBe('a');
  });
});
