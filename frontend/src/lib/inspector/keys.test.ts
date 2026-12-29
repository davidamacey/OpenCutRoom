import {
  applyOps,
  cubicBezierAt,
  opacityAt,
  Timeline,
  trimHead,
  type AdjustmentClip,
  type MediaClip,
  type Timeline as TimelineType,
  type TimelineOp,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { adjustment, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { bezierFrom, curveSamples, maskAt, maskKeyOps, moveHandle, removeMaskKeyOps } from './keys';
import {
  keyEaseOps,
  motionKeyOps,
  opacityKeyOps,
  poseAt,
  removeMotionKeyOps,
  transformOps,
} from './ops';

const base = (extra: object = {}) =>
  Timeline.parse(timeline([track('v1', 'video', [media('a', 0, 0, 4, extra as never)])]));
const clipOf = (tl: TimelineType) => tl.tracks[0]!.clips[0] as MediaClip;
const run = (tl: TimelineType, ...steps: ((t: TimelineType) => TimelineOp[])[]) =>
  steps.reduce((t, step) => applyOps(t, step(t)), tl);

const bezier = moveHandle(moveHandle(bezierFrom('linear'), 0, 0.7, -0.4), 1, 0.2, 1.6);

describe('an adjustment clip', () => {
  it('takes the keys of a recording for its place and its mask, and gives them back', () => {
    const graded = Timeline.parse(
      timeline([
        track('v1', 'video', [media('a', 0, 0, 4)]),
        track('v2', 'video', [adjustment('look', 0, 4, { mask: { shape: 'circle' } as never })]),
      ])
    );
    const look = (tl: TimelineType) => tl.tracks[1]!.clips[0] as AdjustmentClip;
    const moved = run(
      graded,
      (t) => transformOps(t, 'look', { x: 0.1 }, 0),
      (t) => motionKeyOps(t, 'look', 1),
      (t) => transformOps(t, 'look', { scale: 2 }, 3),
      (t) => maskKeyOps(t, 'look', 1, { centerX: 0.2 }),
      (t) => maskKeyOps(t, 'look', 3, { centerX: 0.8 }),
      (t) => keyEaseOps(t, 'look', 1, 'linear')
    );
    expect(look(moved).transform).toMatchObject({ x: 0.1, scale: 1 });
    expect(poseAt(look(moved), 2)).toMatchObject({ x: 0.1, scale: 1.5 });
    expect(maskAt(look(moved), 2).centerX).toBeCloseTo(0.5);
    const still = run(
      moved,
      ...[1, 3].flatMap((at) => [
        (t: TimelineType) => removeMaskKeyOps(t, 'look', at),
        (t: TimelineType) => removeMotionKeyOps(t, 'look', at),
      ])
    );
    expect(look(still).keyframes).toBeUndefined();
  });
});

describe('a bezier made here', () => {
  it('equals the engine’s at 20 points, for a position and for opacity', () => {
    const tl = run(
      base(),
      (t) => motionKeyOps(t, 'a', 0, { x: 0 }),
      (t) => motionKeyOps(t, 'a', 4, { x: 1 }),
      (t) => keyEaseOps(t, 'a', 0, bezier),
      (t) => opacityKeyOps(t, 'a', 0, 0.2, bezier),
      (t) => opacityKeyOps(t, 'a', 4, 0.8)
    );
    const clip = clipOf(Timeline.parse(tl));
    const line = curveSamples(bezier, 20);
    expect(line).toHaveLength(21);
    for (let i = 0; i <= 20; i++) {
      const engine = cubicBezierAt(...bezier, i / 20);
      expect(line[i]![1]).toBeCloseTo(engine, 9);
      expect(poseAt(clip, i / 5).x).toBeCloseTo(engine, 9);
      expect(opacityAt(clip, i / 5)).toBeCloseTo(0.2 + 0.6 * engine, 9);
    }
  });

  it('keeps a handle inside what the engine takes', () => {
    expect(moveHandle([0, 0, 1, 1], 0, -1, 9)).toEqual([0, 3, 1, 1]);
    expect(moveHandle([0, 0, 1, 1], 1, 2, -9)).toEqual([0, 0, 1, -2]);
  });
});

describe('keys', () => {
  it('survive a trim: each moment of the footage keeps its place', () => {
    const tl = run(
      base(),
      (t) => motionKeyOps(t, 'a', 0, { x: 0 }),
      (t) => motionKeyOps(t, 'a', 4, { x: 1 }),
      (t) => keyEaseOps(t, 'a', 0, bezier)
    );
    const trimmed = trimHead(clipOf(tl), 1.5);
    expect(trimmed.keyframes!.map((k) => k.time)).toEqual([-1.5, 2.5]);
    expect(trimmed.keyframes![0]!.ease).toEqual(bezier);
    expect(poseAt(trimmed, 0.5).x).toBeCloseTo(poseAt(clipOf(tl), 2).x, 9);
  });

  it('read a setting a key leaves out as the still one, as the render does', () => {
    const clip = clipOf(
      base({
        transform: { scale: 2 },
        keyframes: [
          { time: 0, transform: { x: 0 } },
          { time: 2, transform: { x: 1, scale: 4 } },
          { time: 4, transform: { x: 1 } },
        ],
      })
    );
    expect(poseAt(clip, 1).scale).toBe(3);
    expect(poseAt(clip, 3).scale).toBe(3);
  });

  it('key the crop once it is keyed, and not before', () => {
    const moving = run(
      base(),
      (t) => motionKeyOps(t, 'a', 0),
      (t) => motionKeyOps(t, 'a', 4)
    );
    expect(clipOf(moving).keyframes![0]!.transform).not.toHaveProperty('cropLeft');
    const cropped = run(
      moving,
      (t) => motionKeyOps(t, 'a', 0, { cropLeft: 0 }),
      (t) => transformOps(t, 'a', { cropLeft: 0.4 }, 4)
    );
    expect(poseAt(clipOf(cropped), 2).cropLeft).toBeCloseTo(0.2, 9);
    expect(clipOf(cropped).transform).toBeUndefined();
  });
});

describe('mask keys', () => {
  const masked = () => base({ mask: { shape: 'circle', radius: 0.5 } });
  const keyed = () =>
    run(
      masked(),
      (t) => maskKeyOps(t, 'a', 0, { radius: 0 }),
      (t) => maskKeyOps(t, 'a', 4, { radius: 1 })
    );

  it('move the mask over the clip and leave the picture’s place alone', () => {
    const clip = clipOf(Timeline.parse(keyed()));
    expect(maskAt(clip, 2).radius).toBeCloseTo(0.5, 9);
    expect(clip.keyframes!.map((k) => k.transform)).toEqual([{}, {}]);
    expect(poseAt(clip, 2)).toMatchObject({ x: 0, scale: 1 });
    // A change of place on a clip with mask keys only is not a keyframe.
    const moved = run(keyed(), (t) => transformOps(t, 'a', { x: 0.2 }, 2));
    expect(clipOf(moved).transform).toMatchObject({ x: 0.2 });
    expect(clipOf(moved).keyframes).toHaveLength(2);
  });

  it('share a time with a position key, and each is removed alone', () => {
    const both = run(keyed(), (t) => motionKeyOps(t, 'a', 0, { x: 0.5 }));
    expect(clipOf(both).keyframes).toHaveLength(2);
    const noMotion = run(both, (t) => removeMotionKeyOps(t, 'a', 0));
    expect(clipOf(noMotion).keyframes![0]).toMatchObject({ transform: {}, mask: { radius: 0 } });
    const noMask = run(both, (t) => removeMaskKeyOps(t, 'a', 0));
    expect(clipOf(noMask).keyframes![0]!.mask).toBeUndefined();
    expect(clipOf(noMask).keyframes![0]!.transform.x).toBe(0.5);
    const none = run(
      keyed(),
      (t) => removeMaskKeyOps(t, 'a', 0),
      (t) => removeMaskKeyOps(t, 'a', 4)
    );
    expect(clipOf(none).keyframes).toBeUndefined();
  });
});
