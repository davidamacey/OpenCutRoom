import { applyOps, clipEnd, Timeline, type MediaClip } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { FPS, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { flatSpeed, frozen, rampKey, retimeOps, reversed } from './speed';

// A recording's picture and sound in sync, a clip after them on each track, and music that must not move.
const base = () =>
  Timeline.parse(
    timeline([
      track('v1', 'video', [media('v', 0, 0, 4), media('v2', 4, 10, 12)]),
      track('a1', 'audio', [media('s', 0, 0, 4), media('s2', 4, 10, 12)]),
      track('a2', 'audio', [media('music', 5, 0, 30, { mediaId: 'm2' })]),
    ])
  );

const placed = (tl: ReturnType<typeof base>) =>
  tl.tracks.flatMap((t) => t.clips.map((c) => [c.id, c.timelineIn, clipEnd(c)]));

describe('retiming', () => {
  it('slows the clip with its linked sound and pushes what follows, leaving other tracks', () => {
    const tl = base();
    expect(placed(applyOps(tl, retimeOps(tl, 'v', flatSpeed(0.5), FPS)))).toEqual([
      ['v', 0, 8],
      ['v2', 8, 10],
      ['s', 0, 8],
      ['s2', 8, 10],
      ['music', 5, 35],
    ]);
  });

  it('closes up behind a faster clip', () => {
    const tl = base();
    const next = applyOps(tl, retimeOps(tl, 's', flatSpeed(2), FPS));
    expect(placed(next).slice(0, 4)).toEqual([
      ['v', 0, 2],
      ['v2', 2, 4],
      ['s', 0, 2],
      ['s2', 2, 4],
    ]);
  });

  it('turns reverse and freeze on and off without moving anything', () => {
    let tl = base();
    const ops = retimeOps(tl, 'v', reversed(true), FPS);
    expect(ops.map((o) => o.op)).toEqual(['updateClip', 'updateClip']);
    tl = applyOps(tl, ops);
    expect((tl.tracks[0]!.clips[0] as MediaClip).reverse).toBe(true);
    tl = applyOps(tl, retimeOps(tl, 'v', reversed(false), FPS));
    expect(tl.tracks[0]!.clips[0]).not.toHaveProperty('reverse');
    tl = applyOps(tl, retimeOps(tl, 'v', frozen(true), FPS));
    expect((tl.tracks[0]!.clips[0] as MediaClip).freezeFrame).toBe(true);
  });

  it('adds a ramp that changes the length, and a flat speed takes it off', () => {
    let tl = base();
    tl = applyOps(tl, retimeOps(tl, 'v', rampKey(0, 2), FPS));
    expect((tl.tracks[0]!.clips[0] as MediaClip).speedKeyframes).toHaveLength(1);
    expect(tl.tracks[0]!.clips[1]!.timelineIn).toBeCloseTo(2, 5);
    tl = applyOps(tl, retimeOps(tl, 'v', flatSpeed(1), FPS));
    expect(tl.tracks[0]!.clips[0]).not.toHaveProperty('speedKeyframes');
    expect(tl.tracks[0]!.clips[1]!.timelineIn).toBeCloseTo(4, 5);
  });
});
