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
      { op: 'rippleDelete', start: 9, end: 10, trackIds: ['v1'] },
    ]);
  });

  it('slips and slides the body with those tools', () => {
    const slip = dragOps(ctx, gesture({ tool: 'slip' }), { delta: 1, target: null }, snap);
    expect(slip.ops).toEqual([
      { op: 'updateClip', clipId: 'b', patch: { sourceIn: 19, sourceOut: 23 } },
    ]);
    expect(slip.label).toBe('Slip a clip');
    const slide = dragOps(ctx, gesture({ tool: 'slide' }), { delta: 1, target: null }, null);
    expect(slide.ops).toEqual([{ op: 'moveClip', clipId: 'b', timelineIn: 7 }]);
  });

  it('gives no ops for a drag that changes nothing', () => {
    expect(dragOps(ctx, gesture({}), { delta: 0, target: null }, null).ops).toEqual([]);
  });
});
