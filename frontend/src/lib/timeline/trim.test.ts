import {
  applyOps,
  clipEnd,
  type MediaClip,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  rippleTrimOps,
  rollOps,
  slideOps,
  slipOps,
  toPlayheadOps,
  trimOps,
  type EditContext,
} from './trim';
import { FPS, asset, assets, caption, media, timeline, track } from './testFixtures';

const MEDIA = assets(asset('m1', 100), asset('still', 0, 'image'));

function ctx(tl: Timeline): EditContext {
  return { timeline: tl, media: MEDIA, fps: FPS };
}

/** Every clip after the ops as [id, timelineIn, end, sourceIn]. */
function after(tl: Timeline, ops: TimelineOp[]): Record<string, number[]> {
  const out = ops.length ? applyOps(tl, ops) : tl;
  const rows: Record<string, number[]> = {};
  for (const t of out.tracks)
    for (const c of t.clips) {
      const row = [c.timelineIn, clipEnd(c)];
      if (c.kind === 'media') row.push(c.sourceIn);
      rows[c.id] = row.map((n) => Math.round(n * 1000) / 1000);
    }
  return rows;
}

const three = timeline([
  track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24), media('c', 8, 30, 34)]),
]);

describe('trimOps', () => {
  const one = timeline([track('v1', 'video', [media('a', 5, 10, 14)])]);

  it('shortens the head and moves the source in point with it', () => {
    expect(after(one, trimOps(ctx(one), ['a'], 'a', 'head', 6))).toEqual({ a: [6, 9, 11] });
  });

  it('extends the head into unused source', () => {
    expect(after(one, trimOps(ctx(one), ['a'], 'a', 'head', 3))).toEqual({ a: [3, 9, 8] });
  });

  it('stops extending where the source ends', () => {
    expect(after(one, trimOps(ctx(one), ['a'], 'a', 'tail', 500))).toEqual({ a: [5, 95, 10] });
  });

  it('never leaves less than one frame', () => {
    const rows = after(one, trimOps(ctx(one), ['a'], 'a', 'tail', 0));
    expect(rows.a[1] - rows.a[0]).toBeCloseTo(1 / FPS, 2);
  });

  it('stops at the neighbouring clip', () => {
    expect(trimOps(ctx(three), ['a'], 'a', 'tail', 6)).toEqual([]);
    expect(trimOps(ctx(three), ['b'], 'b', 'head', 2)).toEqual([]);
  });

  it('trims the linked sound that shares the edge', () => {
    const av = timeline([
      track('v1', 'video', [media('a', 0, 10, 14)]),
      track('a1', 'audio', [media('s', 0, 10, 14)]),
    ]);
    expect(after(av, trimOps(ctx(av), ['a', 's'], 'a', 'tail', 3))).toEqual({
      a: [0, 3, 10],
      s: [0, 3, 10],
    });
  });

  it('follows speed and reverse', () => {
    const tl = timeline([track('v1', 'video', [media('a', 0, 10, 14, { speed: 2 })])]);
    expect(after(tl, trimOps(ctx(tl), ['a'], 'a', 'head', 1))).toEqual({ a: [1, 2, 12] });
    const back = timeline([track('v1', 'video', [media('r', 0, 10, 14, { reverse: true })])]);
    expect(after(back, trimOps(ctx(back), ['r'], 'r', 'tail', 3))).toEqual({ r: [0, 3, 11] });
  });

  it('extends a still and a caption without a source limit', () => {
    const tl = timeline([
      track('v1', 'video', [media('p', 0, 0, 4, { mediaId: 'still' })]),
      track('c1', 'caption', [caption('c', 0, 2)]),
    ]);
    expect(after(tl, trimOps(ctx(tl), ['p'], 'p', 'tail', 400)).p).toEqual([0, 400, 0]);
    expect(after(tl, trimOps(ctx(tl), ['c'], 'c', 'tail', 400)).c).toEqual([0, 400]);
  });
});

describe('rippleTrimOps', () => {
  it('closes up the time a shorter tail leaves', () => {
    expect(after(three, rippleTrimOps(ctx(three), ['a'], 'a', 'tail', 3))).toEqual({
      a: [0, 3, 10],
      b: [3, 7, 20],
      c: [7, 11, 30],
    });
  });

  it('keeps a shortened head where it was and pulls the rest back', () => {
    expect(after(three, rippleTrimOps(ctx(three), ['b'], 'b', 'head', 5))).toEqual({
      a: [0, 4, 10],
      b: [4, 7, 21],
      c: [7, 11, 30],
    });
  });

  it('pushes later clips when the tail grows, and leaves a bed across the point alone', () => {
    const tl = timeline([
      three.tracks[0],
      track('a1', 'audio', [media('bed', 0, 0, 50, { mediaId: 'm1' })]),
    ]);
    expect(after(tl, rippleTrimOps(ctx(tl), ['a'], 'a', 'tail', 5))).toEqual({
      a: [0, 5, 10],
      b: [5, 9, 20],
      c: [9, 13, 30],
      bed: [0, 50, 0],
    });
  });

  it('shortens a tail without cutting a hole in a music bed or shortening a title above', () => {
    const tl = timeline([
      three.tracks[0],
      track('v2', 'video', [caption('title', 2, 6)]),
      track('a2', 'audio', [media('bed', 0, 0, 50, { mediaId: 'm1' })]),
    ]);
    expect(after(tl, rippleTrimOps(ctx(tl), ['a'], 'a', 'tail', 3))).toEqual({
      a: [0, 3, 10],
      b: [3, 7, 20],
      c: [7, 11, 30],
      title: [2, 6],
      bed: [0, 50, 0],
    });
  });

  it('grows the head in place and pushes the rest', () => {
    expect(after(three, rippleTrimOps(ctx(three), ['b'], 'b', 'head', 3))).toEqual({
      a: [0, 4, 10],
      b: [4, 9, 19],
      c: [9, 13, 30],
    });
  });
});

describe('rollOps', () => {
  it('moves the cut between two clips', () => {
    expect(after(three, rollOps(ctx(three), ['b'], 'b', 'head', 5))).toEqual({
      a: [0, 5, 10],
      b: [5, 8, 21],
      c: [8, 12, 30],
    });
    expect(after(three, rollOps(ctx(three), ['b'], 'b', 'tail', 7)).c).toEqual([7, 12, 29]);
  });

  it('does nothing at an edge with no neighbour', () => {
    expect(rollOps(ctx(three), ['c'], 'c', 'tail', 13)).toEqual([]);
  });
});

describe('slipOps', () => {
  it('moves the source window and not the clip', () => {
    expect(after(three, slipOps(ctx(three), ['b'], 'b', 2)).b).toEqual([4, 8, 18]);
  });

  it('stops at the ends of the source', () => {
    expect(after(three, slipOps(ctx(three), ['b'], 'b', 500)).b).toEqual([4, 8, 0]);
    const b = applyOps(three, slipOps(ctx(three), ['b'], 'b', -500)).tracks[0].clips[1];
    expect((b as MediaClip).sourceOut).toBe(100);
  });
});

describe('slideOps', () => {
  it('moves a clip and lets its neighbours follow', () => {
    expect(after(three, slideOps(ctx(three), ['b'], 'b', 1))).toEqual({
      a: [0, 5, 10],
      b: [5, 9, 20],
      c: [9, 12, 31],
    });
  });

  it('stops when a neighbour would disappear', () => {
    const rows = after(three, slideOps(ctx(three), ['b'], 'b', 50));
    expect(rows.c[1] - rows.c[0]).toBeCloseTo(1 / FPS, 2);
  });

  it('slides into free space as far as the next clip', () => {
    const tl = timeline([track('v1', 'video', [media('a', 0, 0, 1), media('b', 4, 0, 1)])]);
    expect(after(tl, slideOps(ctx(tl), ['a'], 'a', 10)).a).toEqual([3, 4, 0]);
  });
});

describe("the engine's own trim ops", () => {
  // A picture and its sound linked as one shot: the engine takes the sound along.
  const linked = timeline([
    track('v1', 'video', [
      media('a', 0, 10, 14, { link: 'L' }),
      media('b', 4, 20, 24, { link: 'M' }),
    ]),
    track('a1', 'audio', [
      media('as', 0, 10, 14, { link: 'L' }),
      media('bs', 4, 20, 24, { link: 'M' }),
    ]),
  ]);

  it('ripples with one rippleTrim, and leaves a linked partner to the engine', () => {
    const ops = rippleTrimOps(ctx(linked), ['a', 'as'], 'a', 'tail', 3);
    expect(ops).toEqual([
      { op: 'rippleTrim', clipId: 'a', edge: 'tail', delta: -1, trackIds: ['v1', 'a1'] },
    ]);
    expect(after(linked, ops)).toEqual({
      a: [0, 3, 10],
      b: [3, 7, 20],
      as: [0, 3, 10],
      bs: [3, 7, 20],
    });
  });

  it('rolls with one rollEdit per cut the engine does not roll already', () => {
    const ops = rollOps(ctx(linked), ['b', 'bs'], 'b', 'head', 5);
    expect(ops).toEqual([{ op: 'rollEdit', leftClipId: 'a', rightClipId: 'b', delta: 1 }]);
    expect(after(linked, ops).bs).toEqual([5, 8, 21]);
  });

  it('slips in source seconds and slides with slipClip and slideClip', () => {
    expect(slipOps(ctx(three), ['b'], 'b', 2)).toEqual([
      { op: 'slipClip', clipId: 'b', delta: -2 },
    ]);
    const fast = timeline([track('v1', 'video', [media('f', 0, 10, 14, { speed: 2 })])]);
    expect(slipOps(ctx(fast), ['f'], 'f', -1)).toEqual([{ op: 'slipClip', clipId: 'f', delta: 2 }]);
    expect(slideOps(ctx(three), ['b'], 'b', 1)).toEqual([
      { op: 'slideClip', clipId: 'b', delta: 1 },
    ]);
  });

  it('leaves a locked track out of a ripple', () => {
    const tl = timeline([three.tracks[0], { ...track('v2', 'video'), locked: true }]);
    expect(rippleTrimOps(ctx(tl), ['a'], 'a', 'tail', 3)).toEqual([
      { op: 'rippleTrim', clipId: 'a', edge: 'tail', delta: -1, trackIds: ['v1'] },
    ]);
  });

  it('gives a selected sound that is in sync but not linked the same new edge', () => {
    const av = timeline([
      track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24)]),
      track('a1', 'audio', [media('s', 0, 10, 14)]),
    ]);
    expect(after(av, rippleTrimOps(ctx(av), ['a', 's'], 'a', 'tail', 5))).toEqual({
      a: [0, 5, 10],
      b: [5, 9, 20],
      s: [0, 5, 10],
    });
  });

  it('keeps a still starting at its first frame when its head is pulled out', () => {
    const tl = timeline([track('v1', 'video', [media('p', 2, 0, 4, { mediaId: 'still' })])]);
    expect(after(tl, trimOps(ctx(tl), ['p'], 'p', 'head', 0)).p).toEqual([0, 6, 0]);
  });
});

describe('toPlayheadOps', () => {
  it('trims the selected clip under the playhead to it', () => {
    expect(after(three, toPlayheadOps(ctx(three), ['b'], 5, 'head', false))).toEqual({
      a: [0, 4, 10],
      b: [5, 8, 21],
      c: [8, 12, 30],
    });
    expect(after(three, toPlayheadOps(ctx(three), ['b'], 5, 'tail', false)).b).toEqual([4, 5, 20]);
  });

  it('ripples the rest along with the ripple variant', () => {
    expect(after(three, toPlayheadOps(ctx(three), ['b'], 5, 'head', true))).toEqual({
      a: [0, 4, 10],
      b: [4, 7, 21],
      c: [7, 11, 30],
    });
  });

  it('takes every clip under the playhead when none is selected, except on a locked track', () => {
    const tl = timeline([
      three.tracks[0],
      { ...track('a1', 'audio', [media('bed', 0, 0, 50)]), locked: true },
    ]);
    const ops = toPlayheadOps(ctx(tl), [], 5, 'tail', false);
    expect(ops.map((o) => o.op === 'updateClip' && o.clipId)).toEqual(['b']);
  });

  it('does nothing with the playhead on a cut', () => {
    expect(toPlayheadOps(ctx(three), ['b'], 4, 'head', false)).toEqual([]);
  });
});
