import { applyOps, clipEnd, Timeline, type MediaClip } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { flatSpeed, frozen, rampKey, retimeOps, reversed } from './speed';

// A recording's picture and linked sound, a linked pair after them, and music that must not move.
const pair = (link: string) => ({ link });
const base = () =>
  Timeline.parse(
    timeline([
      track('v1', 'video', [media('v', 0, 0, 4, pair('one')), media('v2', 4, 10, 12, pair('two'))]),
      track('a1', 'audio', [media('s', 0, 0, 4, pair('one')), media('s2', 4, 10, 12, pair('two'))]),
      track('a2', 'audio', [media('music', 5, 0, 30, { mediaId: 'm2' })]),
    ])
  );

const placed = (tl: ReturnType<typeof base>) =>
  tl.tracks.flatMap((t) => t.clips.map((c) => [c.id, c.timelineIn, clipEnd(c)]));

/** A click on either of the first pair with Linked selection on. */
const BOTH = ['v', 's'];

describe('retiming', () => {
  it('slows the clip with its linked sound and pushes what follows, leaving other tracks', () => {
    const tl = base();
    expect(placed(applyOps(tl, retimeOps(tl, BOTH, flatSpeed(0.5))))).toEqual([
      ['v', 0, 8],
      ['v2', 8, 10],
      ['s', 0, 8],
      ['s2', 8, 10],
      ['music', 5, 35],
    ]);
  });

  it('closes up behind a faster clip', () => {
    const tl = base();
    const next = applyOps(tl, retimeOps(tl, BOTH, flatSpeed(2)));
    expect(placed(next).slice(0, 4)).toEqual([
      ['v', 0, 2],
      ['v2', 2, 4],
      ['s', 0, 2],
      ['s2', 2, 4],
    ]);
  });

  it('turns reverse and freeze on and off without moving anything', () => {
    let tl = base();
    const ops = retimeOps(tl, BOTH, reversed(true));
    expect(ops.map((o) => o.op)).toEqual(['updateClip', 'updateClip']);
    tl = applyOps(tl, ops);
    expect((tl.tracks[0]!.clips[0] as MediaClip).reverse).toBe(true);
    tl = applyOps(tl, retimeOps(tl, BOTH, reversed(false)));
    expect(tl.tracks[0]!.clips[0]).not.toHaveProperty('reverse');
    tl = applyOps(tl, retimeOps(tl, BOTH, frozen(true)));
    expect((tl.tracks[0]!.clips[0] as MediaClip).freezeFrame).toBe(true);
  });

  it('adds a ramp that changes the length, and a flat speed takes it off', () => {
    let tl = base();
    tl = applyOps(tl, retimeOps(tl, BOTH, rampKey(0, 2)));
    expect((tl.tracks[0]!.clips[0] as MediaClip).speedKeyframes).toHaveLength(1);
    expect(tl.tracks[0]!.clips[1]!.timelineIn).toBeCloseTo(2, 5);
    tl = applyOps(tl, retimeOps(tl, BOTH, flatSpeed(1)));
    expect(tl.tracks[0]!.clips[0]).not.toHaveProperty('speedKeyframes');
    expect(tl.tracks[0]!.clips[1]!.timelineIn).toBeCloseTo(4, 5);
  });

  it('closes up only as far as the side left alone allows, so nothing overlaps or loses sync', () => {
    const tl = base();
    const next = applyOps(tl, retimeOps(tl, ['v'], flatSpeed(2)));
    // The sound still plays to 4, so the pair after it stays there, and the picture leaves a gap.
    expect(placed(next).slice(0, 4)).toEqual([
      ['v', 0, 2],
      ['v2', 4, 6],
      ['s', 0, 4],
      ['s2', 4, 6],
    ]);
  });

  it('pushes the whole sound track along when a picture alone gets longer and drags a linked pair', () => {
    const tl = Timeline.parse(
      timeline([
        track('v1', 'video', [
          media('v', 0, 0, 4, pair('one')),
          media('v2', 4, 10, 12, pair('two')),
        ]),
        track('a1', 'audio', [
          media('s', 0, 0, 4, pair('one')),
          media('s2', 4, 10, 12, pair('two')),
          media('after', 6, 20, 22),
        ]),
      ])
    );
    const next = applyOps(tl, retimeOps(tl, ['v'], flatSpeed(0.5)));
    expect(placed(next)).toEqual([
      ['v', 0, 8],
      ['v2', 8, 10],
      ['s', 0, 4],
      ['s2', 8, 10],
      ['after', 10, 12],
    ]);
  });

  it('leaves the sound not retimed where it is when a later piece of the same shot moves', () => {
    const tl = Timeline.parse(
      timeline([
        track('v1', 'video', [media('v', 0, 0, 4, pair('one')), media('v2', 4, 4, 8, pair('one'))]),
        track('a1', 'audio', [media('s', 0, 0, 8, pair('one'))]),
      ])
    );
    const next = applyOps(tl, retimeOps(tl, ['v'], flatSpeed(0.5)));
    expect(placed(next)).toEqual([
      ['v', 0, 8],
      ['v2', 8, 12],
      ['s', 0, 8],
    ]);
    expect(next.tracks.flatMap((t) => t.clips.map((c) => c.link))).toEqual(['one', 'one', 'one']);
  });
});
