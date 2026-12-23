import { applyOps, opacityAt, Timeline, type MediaClip, type TimelineOp } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { PICTURE_DEFS } from './effects';
import { dbFromGain, gainFromDb, RANGES, clamp, SILENT_DB } from './numbers';
import {
  clearLevelKeyOps,
  effectKeyOps,
  effectOps,
  moveEffectKeyOps,
  settingAt,
  fadeOps,
  keyEaseOps,
  levelKeyOps,
  mixLoudnessOps,
  clearOpacityKeyOps,
  motionKeyOps,
  moveOpacityKeyOps,
  muteOps,
  opacityKeyAt,
  opacityKeyOps,
  poseAt,
  removeMotionKeyOps,
  transformOps,
  transitionOps,
  volumeOps,
} from './ops';

const base = (extra: Partial<MediaClip> = {}) =>
  Timeline.parse(
    timeline([track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14, extra)])])
  );

/** Apply through Scarlet's writable schema, as the save does, and return the second clip. */
const after = (tl: ReturnType<typeof base>, ops: TimelineOp[]) =>
  applyOps(tl, ops).tracks[0]!.clips[1] as MediaClip;

describe('numbers', () => {
  it('holds a value inside its bounds and replaces a non-number', () => {
    expect(clamp(100, RANGES.speed)).toBe(32);
    expect(clamp(0, RANGES.speed)).toBe(0.1);
    expect(clamp(NaN, RANGES.opacity)).toBe(1);
  });

  it('converts between linear volume and dB, with silence at the bottom', () => {
    expect(dbFromGain(1)).toBe(0);
    expect(dbFromGain(0)).toBe(SILENT_DB);
    expect(gainFromDb(SILENT_DB)).toBe(0);
    expect(gainFromDb(-6)).toBeCloseTo(0.5012, 4);
    expect(gainFromDb(99)).toBeCloseTo(3.9811, 4);
  });
});

describe('sound edits', () => {
  it('patches only the field that changes, and nothing when it already has the value', () => {
    expect(volumeOps(base(), 'b', -6)).toEqual([
      { op: 'updateClip', clipId: 'b', patch: { volume: 0.5012 } },
    ]);
    expect(volumeOps(base(), 'b', 0)).toEqual([]);
    expect(volumeOps(base(), 'gone', -6)).toEqual([]);
    expect(after(base(), muteOps(base(), 'b', true)).volume).toBe(0);
  });

  it('keeps a fade inside its clip', () => {
    expect(after(base(), fadeOps(base(), 'b', 'audioFadeIn', 9)).audioFadeIn).toBe(4);
  });

  it('adds, replaces and removes level keys, leaving a list the engine takes', () => {
    let tl = base();
    tl = applyOps(tl, levelKeyOps(tl, 'b', 2, -12));
    tl = applyOps(tl, levelKeyOps(tl, 'b', 1, -200));
    tl = applyOps(tl, levelKeyOps(tl, 'b', 2.005, -6));
    const keys = (tl.tracks[0]!.clips[1] as MediaClip).volumeKeyframes!;
    expect(keys.map((k) => [k.time, k.db])).toEqual([
      [1, -96],
      [2.005, -6],
    ]);
    expect(after(tl, levelKeyOps(tl, 'b', 1, null)).volumeKeyframes).toHaveLength(1);
    expect(after(tl, clearLevelKeyOps(tl, 'b')).volumeKeyframes).toEqual([]);
  });

  it('switches an effect on over its old settings and off again', () => {
    const eq = { type: 'eq', enabled: false, params: { bands: [{ frequency: 100 }] } };
    const tl = base({ effects: [eq] });
    const on = after(tl, effectOps(tl, 'b', 'eq', { highpass: 90 }));
    expect(on.effects).toEqual([
      { type: 'eq', enabled: true, params: { bands: [{ frequency: 100 }], highpass: 90 } },
    ]);
    expect(after(tl, effectOps(tl, 'b', 'eq', null)).effects).toEqual([]);
  });

  it('sets the whole mix a loudness without losing its other effects', () => {
    const tl = base();
    tl.audioEffects = [{ type: 'limiter', enabled: true, params: { limitDb: -1 } }];
    const next = applyOps(tl, mixLoudnessOps(tl, -99));
    expect(next.audioEffects?.map((e) => [e.type, e.params.i])).toEqual([
      ['limiter', undefined],
      ['loudnorm', -70],
    ]);
    expect(applyOps(next, mixLoudnessOps(next, null)).audioEffects).toHaveLength(1);
  });
});

describe('picture edits', () => {
  it('changes the still transform of a clip that does not move', () => {
    const clip = after(base(), transformOps(base(), 'b', { scale: 2 }, 1));
    expect(clip.transform).toMatchObject({ scale: 2, x: 0, cropLeft: 0 });
    expect(clip.keyframes).toBeUndefined();
  });

  it('keys a change of place on a moving clip, and crops it without a key', () => {
    let tl = base();
    tl = applyOps(tl, motionKeyOps(tl, 'b', 0, { scale: 1 }));
    tl = applyOps(tl, motionKeyOps(tl, 'b', 4, { scale: 3 }));
    const moved = after(tl, transformOps(tl, 'b', { x: 0.25 }, 2));
    expect(moved.keyframes).toHaveLength(3);
    expect(moved.keyframes![1]).toMatchObject({ time: 2, transform: { x: 0.25, scale: 2 } });
    expect(after(tl, transformOps(tl, 'b', { cropLeft: 0.1 }, 2)).keyframes).toHaveLength(2);
  });

  it('reads the pose between keys and takes the last one off with its list', () => {
    let tl = base();
    tl = applyOps(tl, motionKeyOps(tl, 'b', 1, { x: 0 }));
    tl = applyOps(tl, motionKeyOps(tl, 'b', 3, { x: 1 }));
    tl = applyOps(tl, keyEaseOps(tl, 'b', 1, 'linear'));
    const clip = tl.tracks[0]!.clips[1] as MediaClip;
    expect([0, 1.5, 3, 9].map((t) => poseAt(clip, t).x)).toEqual([0, 0.25, 1, 1]);
    tl = applyOps(tl, removeMotionKeyOps(tl, 'b', 1));
    expect(after(tl, removeMotionKeyOps(tl, 'b', 3)).keyframes).toBeUndefined();
  });

  it('puts a transition on with the style’s own length and way, and takes it off', () => {
    let tl = base();
    tl = applyOps(tl, transitionOps(tl, 'b', { type: 'zoom' }));
    const clip = tl.tracks[0]!.clips[1] as MediaClip;
    expect(clip.transitionIn).toEqual({ type: 'zoom', duration: 0.4, direction: 'in' });
    expect(after(tl, transitionOps(tl, 'b', null)).transitionIn).toBeUndefined();
  });

  it('keeps a dip’s colour and a pack’s identity', () => {
    const dip = after(base(), transitionOps(base(), 'b', { type: 'dip', color: '#ffffff' }));
    expect(dip.transitionIn?.color).toBe('#ffffff');
    const pack = after(
      base(),
      transitionOps(base(), 'b', {
        type: 'pack',
        duration: 1,
        pack: { id: 'p', name: 'Ink', mode: 'luma' },
      })
    );
    expect(pack.transitionIn).toMatchObject({ packId: 'p', packName: 'Ink', packMode: 'luma' });
  });
});

describe('opacity keys', () => {
  const fading = () =>
    base({
      opacity: 0.8,
      opacityKeyframes: [
        { time: 0, opacity: 0, ease: 'linear' },
        { time: 2, opacity: 1, ease: 'linear' },
      ],
    });

  it('adds a key in time order and keeps the ease of the key it replaces', () => {
    const added = after(base(), opacityKeyOps(base(), 'b', 1, 0.5));
    expect(added.opacityKeyframes).toEqual([{ time: 1, opacity: 0.5, ease: 'linear' }]);
    const tl = fading();
    const eased = after(tl, opacityKeyOps(tl, 'b', 2, 0.4, 'easeIn'));
    expect(eased.opacityKeyframes?.[1]).toEqual({ time: 2, opacity: 0.4, ease: 'easeIn' });
    const kept = after(Timeline.parse({ ...tl }), opacityKeyOps(tl, 'b', 1, 3));
    expect(kept.opacityKeyframes?.map((k) => [k.time, k.opacity])).toEqual([
      [0, 0],
      [1, 1],
      [2, 1],
    ]);
  });

  it('reads a key as a share of the opacity, so a key at the value shown changes nothing', () => {
    const clip = after(fading(), []);
    expect(opacityAt(clip, 1)).toBeCloseTo(0.4);
    expect(opacityKeyAt(clip, 1)).toBeCloseTo(0.5);
    expect(opacityKeyAt(after(base(), []), 1)).toBe(1);
  });

  it('moves a key to another time, taking the place of one already there', () => {
    const tl = fading();
    expect(after(tl, moveOpacityKeyOps(tl, 'b', 0, 1.5)).opacityKeyframes).toEqual([
      { time: 1.5, opacity: 0, ease: 'linear' },
      { time: 2, opacity: 1, ease: 'linear' },
    ]);
    expect(after(tl, moveOpacityKeyOps(tl, 'b', 0, 2)).opacityKeyframes).toEqual([
      { time: 2, opacity: 0, ease: 'linear' },
    ]);
    expect(moveOpacityKeyOps(tl, 'b', 3, 1)).toEqual([]);
  });

  it('takes the last key off as null, which the engine reads as removed', () => {
    const one = base({ opacityKeyframes: [{ time: 1, opacity: 0.2, ease: 'hold' }] });
    const ops = opacityKeyOps(one, 'b', 1, null);
    expect(ops).toEqual([{ op: 'updateClip', clipId: 'b', patch: { opacityKeyframes: null } }]);
    expect(after(one, ops).opacityKeyframes).toBeUndefined();
    expect(clearOpacityKeyOps(fading(), 'b')).toEqual(ops);
  });
});

describe('effect keys', () => {
  const colour = PICTURE_DEFS.find((d) => d.type === 'color')!;
  const saturation = colour.params.find((x) => x.key === 'saturation')!;
  const contrast = colour.params.find((x) => x.key === 'contrast')!;
  const graded = (keyframes?: Record<string, unknown>) =>
    base({
      effects: [
        { type: 'vignette', params: { amount: 0.4 }, enabled: true },
        {
          type: 'color',
          params: { saturation: 1.2 },
          enabled: true,
          ...(keyframes && { keyframes }),
        },
      ] as MediaClip['effects'],
    });
  const fade = {
    saturation: [
      { time: 0, value: 1, ease: 'linear' },
      { time: 2, value: 0, ease: 'linear' },
    ],
  };
  const keys = (tl: ReturnType<typeof base>, ops: TimelineOp[]) =>
    after(tl, ops).effects[1]!.keyframes;

  it('adds a key in time order, held in the setting’s bounds, and keeps the curve it replaces', () => {
    const tl = graded();
    expect(keys(tl, effectKeyOps(tl, 'b', 'color', saturation, 1, 9))).toEqual({
      saturation: [{ time: 1, value: 3, ease: 'linear' }],
    });
    const faded = graded(fade);
    const eased = applyOps(faded, effectKeyOps(faded, 'b', 'color', saturation, 2, 0.5, 'easeIn'));
    expect(keys(eased, effectKeyOps(eased, 'b', 'color', saturation, 2.005, 0.25))).toEqual({
      saturation: [fade.saturation[0], { time: 2.005, value: 0.25, ease: 'easeIn' }],
    });
    // Another setting's keys and the effect's values stay.
    const both = after(faded, effectKeyOps(faded, 'b', 'color', contrast, 1, 2));
    expect(Object.keys(both.effects[1]!.keyframes!)).toEqual(['saturation', 'contrast']);
    expect(both.effects[1]!.params).toEqual({ saturation: 1.2 });
    expect(both.effects[0]).toEqual(after(faded, []).effects[0]);
  });

  it('takes the last key off with its list, leaving the value set', () => {
    const one = graded({ saturation: [{ time: 1, value: 0, ease: 'linear' }] });
    const left = after(one, effectKeyOps(one, 'b', 'color', saturation, 1, null));
    expect(left.effects[1]).toEqual({ type: 'color', params: { saturation: 1.2 }, enabled: true });
  });

  it('moves a key to another time, taking the place of one already there', () => {
    const tl = graded(fade);
    expect(keys(tl, moveEffectKeyOps(tl, 'b', 'color', 'saturation', 0, 2))).toEqual({
      saturation: [{ time: 2, value: 1, ease: 'linear' }],
    });
    expect(moveEffectKeyOps(tl, 'b', 'color', 'saturation', 3, 1)).toEqual([]);
    expect(effectKeyOps(tl, 'b', 'blur', saturation, 1, 1)).toEqual([]);
  });

  it('gives a setting’s value at the playhead, keyed or set', () => {
    const [vignette, color] = after(graded(fade), []).effects;
    expect(settingAt(color!, saturation, 0.5)).toBe(0.75);
    expect(settingAt(color!, contrast, 0.5)).toBe(1);
    expect(
      settingAt(vignette!, PICTURE_DEFS.find((d) => d.type === 'vignette')!.params[0]!, 1)
    ).toBe(0.4);
  });
});
