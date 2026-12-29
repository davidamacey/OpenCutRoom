import {
  applyOps,
  MediaAsset,
  SphericalCameraPose,
  Timeline,
  type MediaClip,
  type TimelineOp,
} from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { asset, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { RANGES } from './numbers';
import {
  is360,
  mayBe360,
  moveViewKeyOps,
  removeViewKeyOps,
  removeViewOps,
  setViewOps,
  viewAt,
  viewEaseOps,
  viewKeyOps,
  viewKeys,
} from './sphere';

const base = (extra: Partial<MediaClip> = {}) =>
  Timeline.parse(timeline([track('v1', 'video', [media('a', 0, 10, 14, extra)])]));

const clipOf = (tl: ReturnType<typeof base>) => tl.tracks[0]!.clips[0] as MediaClip;
/** Apply through Scarlet's writable schema, as the save does. */
const after = (tl: ReturnType<typeof base>, ops: TimelineOp[]) => applyOps(tl, ops);

const view = { yaw: 10, pitch: 0, roll: 0, fov: 80 };
const key = (time: number, yaw: number) => ({ ...view, yaw, time, ease: 'linear' as const });
const keyed = (...keys: ReturnType<typeof key>[]) =>
  base({ sphericalCamera: { ...view, keyframes: keys } });

describe('which files take a 360° view', () => {
  const wide = (extra: object) =>
    MediaAsset.parse({ ...asset('m', 4), width: 3840, height: 1920, ...extra });

  it('is the engine’s projection', () => {
    expect(is360(wide({ projection: 'equirectangular' }))).toBe(true);
    expect(is360(wide({}))).toBe(false);
    expect(is360(undefined)).toBe(false);
  });

  it('may be a 2:1 MP4 that was added before the tag was read, and nothing else', () => {
    expect(mayBe360(wide({}))).toBe(true);
    expect(mayBe360(wide({ path: 'CLIP.MP4' }))).toBe(true);
    expect(mayBe360(wide({ path: 'a.mov' }))).toBe(false);
    expect(mayBe360(wide({ height: 2160 }))).toBe(false);
    expect(mayBe360(wide({ kind: 'image' }))).toBe(false);
    expect(mayBe360(wide({ projection: 'equirectangular' }))).toBe(false);
    expect(mayBe360(asset('unmeasured', 4))).toBe(false);
  });
});

describe('the ranges', () => {
  it('are the ones the engine takes', () => {
    const takes = (change: object) => SphericalCameraPose.safeParse({ ...view, ...change }).success;
    for (const [prop, range] of [
      ['yaw', RANGES.sphereTurn],
      ['roll', RANGES.sphereTurn],
      ['pitch', RANGES.spherePitch],
      ['fov', RANGES.sphereFov],
    ] as const) {
      expect(takes({ [prop]: range.min }), `${prop} ${range.min}`).toBe(true);
      expect(takes({ [prop]: range.max }), `${prop} ${range.max}`).toBe(true);
      expect(takes({ [prop]: range.min - 1 }), `${prop} below`).toBe(false);
      expect(takes({ [prop]: range.max + 1 }), `${prop} above`).toBe(false);
    }
  });
});

describe('a still view', () => {
  it('starts ahead and level, and keeps what was not changed', () => {
    expect(viewAt(clipOf(base()), 0)).toEqual({ yaw: 0, pitch: 0, roll: 0, fov: 90 });
    let tl = after(base(), setViewOps(base(), 'a', { yaw: 45 }, 0));
    expect(clipOf(tl).sphericalCamera).toEqual({ yaw: 45, pitch: 0, roll: 0, fov: 90 });
    tl = after(tl, setViewOps(tl, 'a', { fov: 60 }, 0));
    expect(clipOf(tl).sphericalCamera).toEqual({ yaw: 45, pitch: 0, roll: 0, fov: 60 });
  });

  it('adds no key when a value is set to what it already is', () => {
    expect(setViewOps(base({ sphericalCamera: view }), 'a', { yaw: 10 }, 1)).toEqual([]);
  });

  it('holds a value inside the engine’s bounds', () => {
    const tl = after(base(), setViewOps(base(), 'a', { yaw: 500, pitch: -200, fov: 0 }, 0));
    expect(clipOf(tl).sphericalCamera).toMatchObject({ yaw: 180, pitch: -90, fov: 1 });
  });

  it('is taken off whole, and changes nothing on a clip that has gone', () => {
    const set = base({ sphericalCamera: view });
    expect(removeViewOps(set, 'a')).toEqual([
      { op: 'updateClip', clipId: 'a', patch: { sphericalCamera: null } },
    ]);
    expect(clipOf(after(set, removeViewOps(set, 'a'))).sphericalCamera).toBeUndefined();
    expect(removeViewOps(base(), 'a')).toEqual([]);
    expect(setViewOps(base(), 'gone', { yaw: 1 }, 0)).toEqual([]);
  });
});

describe('view keys', () => {
  it('keeps the view shown as a key, with the engine’s default curve', () => {
    const set = base({ sphericalCamera: view });
    const tl = after(set, viewKeyOps(set, 'a', 1));
    expect(viewKeys(clipOf(tl))).toEqual([key(1, 10)]);
  });

  it('takes a change at the playhead as a key once the view moves', () => {
    const tl = after(keyed(key(0, 0)), setViewOps(keyed(key(0, 0)), 'a', { yaw: 90 }, 2));
    expect(viewKeys(clipOf(tl))).toEqual([key(0, 0), key(2, 90)]);
    expect(viewAt(clipOf(tl), 1).yaw).toBe(45);
    // A key already there keeps its curve.
    let eased = after(tl, viewEaseOps(tl, 'a', 2, 'easeIn'));
    eased = after(eased, setViewOps(eased, 'a', { pitch: 5 }, 2.005));
    expect(viewKeys(clipOf(eased))[1]).toMatchObject({ yaw: 90, pitch: 5, ease: 'easeIn' });
    expect(viewKeys(clipOf(eased))).toHaveLength(2);
  });

  it('turns across the seam the short way', () => {
    const tl = keyed(key(0, 170), key(2, -150));
    expect(viewAt(clipOf(tl), 0.5).yaw).toBe(-180);
    expect(viewAt(clipOf(tl), 1).yaw).toBe(-170);
    const at = after(tl, viewKeyOps(tl, 'a', 0.25));
    expect(viewKeys(clipOf(at))[1]).toEqual(key(0.25, 175));
  });

  it('moves a key, and keeps the last one’s view when the keys go', () => {
    let tl = keyed(key(0, 0), key(2, 90));
    tl = after(tl, moveViewKeyOps(tl, 'a', 2, 3));
    expect(viewKeys(clipOf(tl)).map((k) => k.time)).toEqual([0, 3]);
    tl = after(tl, removeViewKeyOps(tl, 'a', 0));
    expect(viewKeys(clipOf(tl))).toEqual([key(3, 90)]);
    tl = after(tl, removeViewKeyOps(tl, 'a', 3));
    expect(clipOf(tl).sphericalCamera).toEqual({ ...view, yaw: 90 });
    expect(moveViewKeyOps(tl, 'a', 3, 1)).toEqual([]);
  });
});
