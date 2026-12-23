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

describe('retiming several clips at once', () => {
  const cut = (v: ReturnType<typeof media>[], a: ReturnType<typeof media>[], b = [] as typeof a) =>
    Timeline.parse(
      timeline([track('v1', 'video', v), track('a1', 'audio', a), track('a2', 'audio', b)])
    );
  const other = { mediaId: 'm2' };
  /** Where each track's clips play after the retime, by id. */
  const after = (
    tl: ReturnType<typeof base>,
    ids: string[],
    change: Parameters<typeof retimeOps>[2]
  ) =>
    applyOps(tl, retimeOps(tl, ids, change)).tracks.map((t) =>
      t.clips.map((c) => [c.id, c.timelineIn, clipEnd(c)])
    );

  it('closes up a track of its own, though another clip picked is held back by its sound', () => {
    const tl = cut(
      [media('v', 0, 0, 4, pair('one')), media('v2', 4, 10, 12, pair('two'))],
      [media('s', 0, 0, 4, pair('one')), media('s2', 4, 10, 12, pair('two'))],
      [media('m', 0, 0, 4, other), media('n', 4, 10, 14, other)]
    );
    expect(after(tl, ['v', 'm'], flatSpeed(2))).toEqual([
      [
        ['v', 0, 2],
        ['v2', 4, 6],
      ],
      [
        ['s', 0, 4],
        ['s2', 4, 6],
      ],
      [
        ['m', 0, 2],
        ['n', 2, 6],
      ],
    ]);
  });

  it('keeps a later pair together where only one of its tracks can close up', () => {
    const tl = cut(
      [media('a', 0, 0, 4), media('b', 4, 10, 14, pair('one'))],
      [media('x', 0, 0, 4, other), media('bs', 4, 10, 14, pair('one'))]
    );
    expect(after(tl, ['a', 'b', 'bs'], flatSpeed(2))).toEqual([
      [
        ['a', 0, 2],
        ['b', 4, 6],
      ],
      [
        ['x', 0, 4],
        ['bs', 4, 6],
      ],
      [],
    ]);
  });

  it('pushes a later pair as far as its longer track needs, and what follows it', () => {
    const tl = cut(
      [media('a', 0, 0, 4), media('b', 4, 10, 12, pair('one'))],
      [media('x', 0, 0, 2, other), media('bs', 4, 10, 12, pair('one')), media('c', 6, 20, 21)]
    );
    expect(after(tl, ['a', 'x'], flatSpeed(0.5))).toEqual([
      [
        ['a', 0, 8],
        ['b', 8, 10],
      ],
      [
        ['x', 0, 4],
        ['bs', 8, 10],
        ['c', 10, 11],
      ],
      [],
    ]);
  });

  it('moves each piece of a bladed recording to its own place, not the piece beside it', () => {
    const pieces = (side: string) =>
      [0, 1, 2].map((i) => media(`${side}${i}`, i * 4, i * 4, i * 4 + 4, pair('one')));
    const tl = cut(pieces('p'), pieces('q'));
    const next = applyOps(tl, retimeOps(tl, ['p0', 'q0', 'p1', 'q1', 'p2', 'q2'], flatSpeed(0.5)));
    for (const [i, side] of ['p', 'q'].entries()) {
      expect(next.tracks[i]!.clips.map((c) => [c.id, c.timelineIn, c.link])).toEqual([
        [`${side}0`, 0, 'one'],
        [`${side}1`, 8, 'one'],
        [`${side}2`, 16, 'one'],
      ]);
    }
  });
});
