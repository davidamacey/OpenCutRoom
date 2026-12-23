import { describe, expect, it } from 'vitest';
import { dragOps, type Gesture } from './drag';
import { FPS, asset, assets, media, timeline, track } from './testFixtures';

const ctx = {
  timeline: timeline([track('v1', 'video', [media('a', 0, 10, 14), media('b', 6, 20, 24)])]),
  media: assets(asset('m1', 100)),
  fps: FPS,
};
const gesture = (over: Partial<Gesture>): Gesture => ({
  tool: 'select',
  zone: 'body',
  clipId: 'b',
  ids: ['b'],
  ...over,
});
const snap = { points: [0, 4], pps: 100 };

describe('dragOps', () => {
  it('moves a clip and snaps it to the edge it is near', () => {
    const result = dragOps(ctx, gesture({}), { delta: -1.95, target: null }, snap);
    expect(result.ops).toEqual([{ op: 'moveClip', clipId: 'b', timelineIn: 4 }]);
    expect(result.snapLine).toBe(4);
  });

  it('lands a move on a whole frame when nothing is near', () => {
    const result = dragOps(ctx, gesture({}), { delta: 1.0101, target: null }, null);
    expect(result.ops).toEqual([{ op: 'moveClip', clipId: 'b', timelineIn: 7 }]);
  });

  it('trims the dragged edge with the select tool and ripples with the ripple tool', () => {
    const drop = { delta: -1, target: null };
    expect(dragOps(ctx, gesture({ zone: 'tail' }), drop, null).ops.map((o) => o.op)).toEqual([
      'updateClip',
    ]);
    expect(dragOps(ctx, gesture({ zone: 'tail', tool: 'ripple' }), drop, null).ops).toEqual([
      { op: 'rippleTrim', clipId: 'b', edge: 'tail', delta: -1, trackIds: ['v1'] },
    ]);
  });

  it('slips and slides the body with those tools', () => {
    const slip = dragOps(ctx, gesture({ tool: 'slip' }), { delta: 1, target: null }, snap);
    expect(slip.ops).toEqual([{ op: 'slipClip', clipId: 'b', delta: -1 }]);
    expect(slip.label).toBe('Slip a clip');
    const slide = dragOps(ctx, gesture({ tool: 'slide' }), { delta: 1, target: null }, null);
    expect(slide.ops).toEqual([{ op: 'slideClip', clipId: 'b', delta: 1 }]);
  });

  it('rolls the cut the dragged edge sits on, a frame at a time', () => {
    const cut = {
      ...ctx,
      timeline: timeline([track('v1', 'video', [media('a', 0, 10, 14), media('b', 4, 20, 24)])]),
    };
    const roll = dragOps(
      cut,
      gesture({ zone: 'head', tool: 'roll' }),
      { delta: 0.51, target: null },
      null
    );
    expect(roll.ops).toEqual([{ op: 'rollEdit', leftClipId: 'a', rightClipId: 'b', delta: 0.5 }]);
    expect(roll.label).toBe('Roll an edit');
  });

  it('moves one side of a linked shot alone: the other is unlinked for the edit and linked again', () => {
    const av = {
      ...ctx,
      timeline: timeline([
        track('v1', 'video', [media('p', 0, 10, 14, { link: 'L' })]),
        track('a1', 'audio', [media('s', 0, 10, 14, { link: 'L' })]),
      ]),
    };
    const ops = dragOps(
      av,
      gesture({ clipId: 'p', ids: ['p'] }),
      { delta: 1, target: null },
      null
    ).ops;
    expect(ops).toEqual([
      { op: 'updateClip', clipId: 's', patch: { link: null } },
      { op: 'moveClip', clipId: 'p', timelineIn: 1 },
      { op: 'updateClip', clipId: 's', patch: { link: 'L' } },
    ]);
    const both = dragOps(
      av,
      gesture({ clipId: 'p', ids: ['p', 's'] }),
      { delta: 1, target: null },
      null
    );
    expect(both.ops.map((o) => o.op)).toEqual(['moveClip', 'moveClip']);
  });

  it('gives no ops for a drag that changes nothing', () => {
    expect(dragOps(ctx, gesture({}), { delta: 0, target: null }, null).ops).toEqual([]);
  });
});
