// A title goes over the picture, and a changed one keeps its place.
import { describe, expect, it } from 'vitest';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { retitleOps, titleOps, titleRoom } from './place';

const base = (...clips: ReturnType<typeof media>[]) =>
  timeline([track('v1', 'video', clips), track('a1', 'audio')]);

describe('titleOps', () => {
  it('makes a track over the footage, even over a gap in it', () => {
    for (const at of [1, 20]) {
      const { ops, clipId } = titleOps(base(media('a', 0, 0, 10)), 'm9', at, 4);
      expect(ops.map((o) => o.op)).toEqual(['addTrack', 'overwriteClip']);
      expect(ops[0]).toMatchObject({ track: { kind: 'video', name: 'V2' } });
      expect(ops[1]).toMatchObject({
        clip: { id: clipId, mediaId: 'm9', timelineIn: at, sourceIn: 0, sourceOut: 4 },
      });
    }
  });

  it('uses a free track above what plays there', () => {
    const tl = timeline([
      track('v1', 'video', [media('a', 0, 0, 10)]),
      track('v2', 'video', [media('b', 20, 0, 5)]),
    ]);
    expect(titleOps(tl, 'm9', 2, 4).ops).toMatchObject([{ op: 'overwriteClip', trackId: 'v2' }]);
  });

  it('never goes under or over another clip', () => {
    const tl = timeline([
      track('v1', 'video', [media('a', 0, 0, 10)]),
      track('v2', 'video', [media('b', 3, 0, 5)]),
    ]);
    expect(titleOps(tl, 'm9', 2, 4).ops[0]).toMatchObject({
      op: 'addTrack',
      track: { name: 'V3' },
    });
  });
});

describe('retitleOps', () => {
  const tl = base(media('a', 0, 0, 4), media('b', 6, 0, 3));

  it('swaps the graphic and keeps the clip where it is', () => {
    expect(retitleOps('a', 'm9', 5)).toEqual([
      {
        op: 'updateClip',
        clipId: 'a',
        patch: { mediaId: 'm9', sourceIn: 0, sourceOut: 5, speed: 1 },
      },
    ]);
  });

  it('knows the room up to the next clip of its track', () => {
    expect(titleRoom(tl, 'a')).toBe(6);
    expect(titleRoom(tl, 'b')).toBe(Infinity);
    expect(titleRoom(tl, 'gone')).toBeNull();
  });
});
