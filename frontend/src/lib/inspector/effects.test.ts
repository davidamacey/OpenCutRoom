import type { Effect } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  bandsChange,
  defaults,
  eqBands,
  LOUDNESS_PARAMS,
  paramValue,
  SOUND_DEFS,
  withEffect,
  type EffectDef,
} from './effects';

const def = (type: string): EffectDef => SOUND_DEFS.find((d) => d.type === type)!;
const effect = (type: string, params: Record<string, unknown>): Effect => ({
  type,
  params,
  enabled: true,
});

describe('sound effect parameters', () => {
  it('offers every setting the renderer reads for the filters and dynamics', () => {
    const keys = (type: string) => def(type).params.map((p) => p.key);
    expect(keys('highpass')).toEqual(['frequency', 'poles', 'width']);
    expect(keys('lowpass')).toEqual(['frequency', 'poles', 'width']);
    expect(keys('compressor')).toEqual([
      'thresholdDb',
      'ratio',
      'attack',
      'release',
      'makeupDb',
      'knee',
    ]);
    expect(keys('limiter')).toEqual(['limitDb', 'attack', 'release']);
    expect(LOUDNESS_PARAMS.map((p) => p.key)).toEqual(['tp', 'lra']);
  });

  it('offers the expander’s envelope and ratio, with the renderer’s bounds and starting values', () => {
    expect(def('expander').params.map((p) => [p.key, p.min, p.max, p.fallback])).toEqual([
      ['thresholdDb', -96, 0, -45],
      ['rangeDb', -96, 0, -12],
      ['ratio', 1, 20, 2],
      ['attack', 0.01, 9000, 5],
      ['release', 0.01, 9000, 150],
    ]);
  });

  it('shows an attack or release written under its other name, which the renderer also reads', () => {
    const shown = (type: string, params: Record<string, unknown>, key: string) =>
      paramValue(
        effect(type, params),
        def(type).params.find((p) => p.key === key)!
      );
    expect(shown('expander', { attackMs: 40 }, 'attack')).toBe(40);
    expect(shown('compressor', { releaseMs: 900 }, 'release')).toBe(900);
    expect(shown('limiter', { attackMs: 9, attack: 3 }, 'attack')).toBe(3);
  });

  it('leaves an optional setting out until it is asked for', () => {
    expect(defaults(def('highpass'))).toEqual({ frequency: 80, poles: 2 });
    expect(defaults(def('lowpass'))).toEqual({ frequency: 12000, poles: 2 });
    expect(defaults(def('eq'))).toEqual({ highpass: 80, lowpass: 12000 });
  });

  it('takes a parameter off when it is set to nothing', () => {
    const next = withEffect([effect('eq', { highpass: 80, lowpass: 9000 })], 'eq', {
      lowpass: undefined,
    });
    expect(next[0]!.params).toStrictEqual({ highpass: 80 });
  });
});

describe('a keyed effect', () => {
  it('keeps its keys when another of its settings changes', () => {
    const keyframes = { saturation: [{ time: 0, value: 0, ease: 'linear' as const }] };
    const [next] = withEffect([{ ...effect('color', { saturation: 1 }), keyframes }], 'color', {
      exposure: 1,
    });
    expect(next!.keyframes).toEqual(keyframes);
  });
});

describe('equaliser bands', () => {
  it('reads the list, and the one-band shorthand the renderer also takes', () => {
    expect(eqBands(effect('eq', { bands: [{ f: 200, gain: -3, q: 2 }] }))).toEqual([
      { frequency: 200, gain: -3, width: 2 },
    ]);
    expect(eqBands(effect('eq', { frequency: 500, gain: 4 }))).toEqual([
      { frequency: 500, gain: 4, width: 1 },
    ]);
    expect(eqBands(effect('eq', { highpass: 80 }))).toEqual([]);
  });

  it('writes the list, held in the renderer’s bounds, and drops the shorthand', () => {
    const next = withEffect(
      [effect('eq', { frequency: 500, gain: 4, highpass: 80 })],
      'eq',
      bandsChange([{ frequency: 500, gain: 90, width: 0 }])
    );
    expect(next[0]!.params).toStrictEqual({
      highpass: 80,
      bands: [{ frequency: 500, gain: 40, width: 0.1 }],
    });
  });
});
