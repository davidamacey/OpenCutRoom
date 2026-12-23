import type { Effect } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  bandsChange,
  defaults,
  eqBands,
  LOUDNESS_PARAMS,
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
