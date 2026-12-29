// The clip effects a person can switch on, with the parameters Scarlet's renderer reads for each
// (packages/render/src/effects.ts at v0.1.1683, and `chromaKey` and `stabilize` from engine/patches, effects lane
// F7). Bounds and starting values are the renderer's own. The engine serves no list of them; one it does not know is saved and left out of the render.
// LUTs and loudness have their own controls. An effect not listed here, such as a grade, is kept and can only be
// removed.
import { EFFECT_NAMES, type Effect } from '@scarlet/timeline';
import { clamp, type NumberSpec } from './numbers';

export interface EffectParam extends NumberSpec {
  key: string;
  label: string;
  /** A setting the effect works without: `on` sets it when the effect is switched on, `off` leaves it out. */
  optional?: 'on' | 'off';
  /** Another name the renderer reads it by, when `key` is not written. */
  also?: string;
}

/** A `#RRGGBB` parameter. */
export interface ColorParam {
  key: string;
  label: string;
  fallback: string;
}

export interface EffectDef {
  type: string;
  label: string;
  params: EffectParam[];
  colors?: ColorParam[];
  /** What to know before using it. */
  note?: string;
  /** Offered only on a clip that already has it: another effect's settings cover the same ground. */
  whenSet?: true;
}

const p = (
  key: string,
  label: string,
  min: number,
  max: number,
  step: number,
  fallback: number,
  optional?: EffectParam['optional']
): EffectParam => ({ key, label, min, max, step, fallback, ...(optional && { optional }) });

/** The envelope of a compressor, expander or limiter, in milliseconds. */
const attack = (min: number, max: number, step: number, fallback: number): EffectParam => ({
  ...p('attack', 'Attack (ms)', min, max, step, fallback),
  also: 'attackMs',
});
const release = (min: number, max: number, step: number, fallback: number): EffectParam => ({
  ...p('release', 'Release (ms)', min, max, step, fallback),
  also: 'releaseMs',
});

/** The settings of a one-frequency filter; `hz` is where it starts. */
const filter = (hz: number) => [
  p('frequency', 'Cutoff (Hz)', 1, 20000, 10, hz),
  p('poles', 'Slope (1 or 2 poles)', 1, 2, 1, 2),
  p('width', 'Width (Q)', 0.1, 100, 0.001, 0.707, 'off'),
];

const region = [
  p('left', 'Left', 0, 1, 0.01, 0.35),
  p('top', 'Top', 0, 1, 0.01, 0.35),
  p('right', 'Right', 0, 1, 0.01, 0.65),
  p('bottom', 'Bottom', 0, 1, 0.01, 0.65),
];

export const SOUND_DEFS: EffectDef[] = [
  {
    type: 'voiceCleanup',
    label: 'Clean up voice',
    params: [p('mix', 'Amount', 0, 1, 0.01, 0.67)],
  },
  {
    type: 'denoise',
    label: 'Reduce noise',
    params: [
      p('amount', 'Reduction (dB)', 0.01, 97, 1, 12),
      p('noiseFloor', 'Noise floor (dBFS)', -80, -20, 1, -25),
    ],
  },
  {
    type: 'deesser',
    label: 'Soften sibilance',
    params: [p('intensity', 'Amount', 0, 1, 0.01, 0.5)],
  },
  { type: 'declick', label: 'Remove clicks', params: [p('threshold', 'Threshold', 1, 100, 1, 2)] },
  {
    type: 'eq',
    label: 'Equaliser',
    params: [
      p('highpass', 'Cut below (Hz)', 1, 20000, 10, 80, 'on'),
      p('lowpass', 'Cut above (Hz)', 1, 20000, 100, 12000, 'on'),
    ],
  },
  { type: 'highpass', label: 'High-pass filter', params: filter(80) },
  { type: 'lowpass', label: 'Low-pass filter', params: filter(12000) },
  {
    type: 'compressor',
    label: 'Compressor',
    params: [
      p('thresholdDb', 'Threshold (dB)', -60, 0, 1, -18),
      p('ratio', 'Ratio', 1, 20, 0.5, 3),
      attack(0.01, 2000, 0.01, 20),
      release(0.01, 9000, 0.01, 250),
      p('makeupDb', 'Make-up (dB)', 0, 36, 0.5, 0),
      p('knee', 'Knee', 1, 8, 0.1, 2.8),
    ],
  },
  {
    type: 'expander',
    label: 'Expander',
    params: [
      p('thresholdDb', 'Threshold (dB)', -96, 0, 1, -45),
      p('rangeDb', 'Range (dB)', -96, 0, 1, -12),
      p('ratio', 'Ratio', 1, 20, 0.5, 2),
      attack(0.01, 9000, 0.01, 5),
      release(0.01, 9000, 0.01, 150),
    ],
  },
  {
    type: 'limiter',
    label: 'Limiter',
    params: [
      p('limitDb', 'Ceiling (dB)', -24, 0, 0.5, -1),
      attack(0.1, 80, 0.1, 5),
      release(1, 8000, 1, 50),
    ],
  },
  { type: 'reverb', label: 'Reverb', params: [p('mix', 'Amount', 0.01, 1, 0.01, 0.3)] },
  { type: 'pan', label: 'Pan', params: [p('value', 'Left to right', -1, 1, 0.05, 0)] },
];

/** What a loudness target takes besides the target itself. */
export const LOUDNESS_PARAMS: EffectParam[] = [
  p('tp', 'True peak (dBTP)', -9, 0, 0.5, -1.5),
  p('lra', 'Loudness range (LU)', 1, 50, 1, 11),
];

/** A colour effect of one setting, such as the assistant adds; the renderer also reads it as `amount`. */
const single = (
  type: string,
  label: string,
  min: number,
  max: number,
  step: number,
  fallback: number
): EffectDef => ({
  type,
  label,
  params: [{ ...p('value', 'Level', min, max, step, fallback), also: 'amount' }],
  whenSet: true,
});

export const PICTURE_DEFS: EffectDef[] = [
  {
    type: 'color',
    label: 'Colour correction',
    params: [
      p('exposure', 'Exposure', -3, 3, 0.05, 0),
      p('brightness', 'Brightness', -1, 1, 0.01, 0),
      p('contrast', 'Contrast', 0, 3, 0.05, 1),
      p('saturation', 'Saturation', 0, 3, 0.05, 1),
      p('gamma', 'Gamma', 0.1, 10, 0.05, 1),
      p('warmth', 'Warmth', -1, 1, 0.05, 0),
      p('tint', 'Tint', -1, 1, 0.05, 0),
    ],
  },
  single('brightness', 'Brightness effect', -1, 1, 0.01, 0),
  single('contrast', 'Contrast effect', 0, 3, 0.05, 1),
  single('saturation', 'Saturation effect', 0, 3, 0.05, 1),
  { type: 'blur', label: 'Blur', params: [p('sigma', 'Radius', 0.1, 60, 0.5, 5)] },
  { type: 'sharpen', label: 'Sharpen', params: [p('amount', 'Amount', 0, 5, 0.1, 1)] },
  { type: 'vignette', label: 'Vignette', params: [p('amount', 'Amount', 0.01, 1, 0.01, 0.5)] },
  { type: 'grain', label: 'Film grain', params: [p('amount', 'Amount', 0.01, 1, 0.01, 0.15)] },
  {
    type: 'videoDenoise',
    label: 'Reduce picture noise',
    params: [p('amount', 'Amount', 0.01, 1, 0.01, 0.3)],
  },
  {
    type: 'spotBlur',
    label: 'Blur an area',
    params: [...region, p('sigma', 'Radius', 0.5, 100, 0.5, 20)],
  },
  {
    type: 'pixelate',
    label: 'Pixelate an area',
    params: [...region, p('blockSize', 'Block size', 2, 128, 1, 16)],
  },
  {
    type: 'chromaKey',
    label: 'Key out a colour',
    colors: [{ key: 'color', label: 'Screen colour', fallback: '#00B140' }],
    params: [
      p('similarity', 'Closeness', 0.01, 1, 0.01, 0.12),
      p('blend', 'Edge softness', 0, 1, 0.01, 0.06),
      p('spill', 'Spill removal', 0, 1, 0.01, 1),
    ],
    note: 'The new background goes on a video track below this one. A keyed HDR clip renders in 8-bit.',
  },
  {
    type: 'stabilize',
    label: 'Steady the picture',
    // The renderer takes 16, 32, 48 or 64 pixels: the step keeps the field on those.
    params: [p('radius', 'Shake to follow (px)', 16, 64, 16, 16)],
    note: 'Takes out about a fifth of the shake and mirrors the edges: scale the clip up a little to hide them.',
  },
];

/** What an effect is called where it is set, else the engine's own name for it. */
export const pictureEffectName = (type: string): string =>
  PICTURE_DEFS.find((def) => def.type === type)?.label ??
  EFFECT_NAMES[type]?.replace('Color', 'Colour') ??
  type;

export const findEffect = (effects: readonly Effect[], type: string): Effect | undefined =>
  effects.find((e) => e.type === type && e.enabled);

export const paramValue = (effect: Effect, param: EffectParam): number =>
  clamp(
    Number(effect.params[param.key] ?? effect.params[param.also ?? param.key] ?? param.fallback),
    param
  );

export interface EqBand {
  frequency: number;
  gain: number;
  width: number;
}

export const BAND_PARAMS: (EffectParam & { key: keyof EqBand })[] = [
  { key: 'frequency', label: 'Frequency (Hz)', min: 1, max: 20000, step: 1, fallback: 1000 },
  { key: 'gain', label: 'Boost or cut (dB)', min: -40, max: 40, step: 0.5, fallback: 0 },
  { key: 'width', label: 'Width (Q)', min: 0.1, max: 100, step: 0.1, fallback: 1 },
];

/** An equaliser's bands: its list, or the single band written straight into its parameters. */
export function eqBands(effect: Effect): EqBand[] {
  const { bands, frequency } = effect.params;
  const list = Array.isArray(bands) ? bands : frequency !== undefined ? [effect.params] : [];
  return (list as Record<string, unknown>[]).map((band) => ({
    frequency: Number(band.frequency ?? band.f),
    gain: Number(band.gain ?? 0),
    width: Number(band.width ?? band.q ?? 1),
  }));
}

/** The change that gives an equaliser exactly these bands. */
export const bandsChange = (bands: readonly EqBand[]): Record<string, unknown> => ({
  bands: bands.map(
    (band) =>
      Object.fromEntries(
        BAND_PARAMS.map((param) => [param.key, clamp(band[param.key], param)])
      ) as unknown as EqBand
  ),
  frequency: undefined,
  f: undefined,
  gain: undefined,
  width: undefined,
  q: undefined,
});

/**
 * `effects` with `type` switched on and `change` in its parameters; parameters not named are kept and those named
 * `undefined` are taken off. A new effect starts from `change`. With `change` null, every effect of the type is
 * removed.
 */
export function withEffect(
  effects: readonly Effect[],
  type: string,
  change: Record<string, unknown> | null
): Effect[] {
  if (!change) return effects.filter((e) => e.type !== type);
  const at = effects.findIndex((e) => e.type === type);
  if (at < 0) return [...effects, { type, params: change, enabled: true }];
  const set = (params: Record<string, unknown>) =>
    Object.fromEntries(Object.entries(params).filter(([, value]) => value !== undefined));
  return effects.map((e, i) =>
    i === at ? { ...e, params: set({ ...e.params, ...change }), enabled: true } : e
  );
}

/** The parameters an effect is switched on with. */
export const defaults = (def: EffectDef): Record<string, number | string> =>
  Object.fromEntries([
    ...def.params.filter((x) => x.optional !== 'off').map((param) => [param.key, param.fallback]),
    ...(def.colors ?? []).map((color) => [color.key, color.fallback]),
  ]);
