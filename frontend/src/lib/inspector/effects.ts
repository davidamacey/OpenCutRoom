// The clip effects a person can switch on, with the parameters Scarlet's renderer reads for each
// (packages/render/src/effects.ts at v0.1.1538, and `chromaKey` and `stabilize` from engine/patches, effects lane
// F7). The engine serves no list of them; one it does not know is saved and left out of the render.
// LUTs and loudness have their own controls. An effect not listed here, such as a grade, is kept and can only be
// removed.
import type { Effect } from '@scarlet/timeline';
import { clamp, type NumberSpec } from './numbers';

export interface EffectParam extends NumberSpec {
  key: string;
  label: string;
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
}

const p = (
  key: string,
  label: string,
  min: number,
  max: number,
  step: number,
  fallback: number
): EffectParam => ({ key, label, min, max, step, fallback });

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
    label: 'Band limit',
    params: [
      p('highpass', 'Cut below (Hz)', 20, 2000, 10, 80),
      p('lowpass', 'Cut above (Hz)', 1000, 20000, 100, 12000),
    ],
  },
  {
    type: 'compressor',
    label: 'Compressor',
    params: [
      p('thresholdDb', 'Threshold (dB)', -60, 0, 1, -18),
      p('ratio', 'Ratio', 1, 20, 0.5, 3),
      p('makeupDb', 'Make-up (dB)', 0, 36, 0.5, 0),
    ],
  },
  {
    type: 'expander',
    label: 'Expander',
    params: [
      p('thresholdDb', 'Threshold (dB)', -96, 0, 1, -45),
      p('rangeDb', 'Range (dB)', -96, 0, 1, -12),
    ],
  },
  { type: 'limiter', label: 'Limiter', params: [p('limitDb', 'Ceiling (dB)', -24, 0, 0.5, -1)] },
  { type: 'reverb', label: 'Reverb', params: [p('mix', 'Amount', 0.01, 1, 0.01, 0.3)] },
  { type: 'pan', label: 'Pan', params: [p('value', 'Left to right', -1, 1, 0.05, 0)] },
];

export const PICTURE_DEFS: EffectDef[] = [
  {
    type: 'color',
    label: 'Colour correction',
    params: [
      p('exposure', 'Exposure', -3, 3, 0.05, 0),
      p('contrast', 'Contrast', 0, 3, 0.05, 1),
      p('saturation', 'Saturation', 0, 3, 0.05, 1),
      p('warmth', 'Warmth', -1, 1, 0.05, 0),
      p('tint', 'Tint', -1, 1, 0.05, 0),
    ],
  },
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

export const findEffect = (effects: readonly Effect[], type: string): Effect | undefined =>
  effects.find((e) => e.type === type && e.enabled);

export const paramValue = (effect: Effect, param: EffectParam): number =>
  clamp(Number(effect.params[param.key] ?? param.fallback), param);

/**
 * `effects` with `type` switched on and `change` in its parameters; parameters not named are kept. A new effect
 * starts from `change`. With `change` null, every effect of the type is removed.
 */
export function withEffect(
  effects: readonly Effect[],
  type: string,
  change: Record<string, unknown> | null
): Effect[] {
  if (!change) return effects.filter((e) => e.type !== type);
  const at = effects.findIndex((e) => e.type === type);
  if (at < 0) return [...effects, { type, params: change, enabled: true }];
  return effects.map((e, i) =>
    i === at ? { type, params: { ...e.params, ...change }, enabled: true } : e
  );
}

/** The parameters an effect is switched on with. */
export const defaults = (def: EffectDef): Record<string, number | string> =>
  Object.fromEntries([
    ...def.params.map((param) => [param.key, param.fallback]),
    ...(def.colors ?? []).map((color) => [color.key, color.fallback]),
  ]);
