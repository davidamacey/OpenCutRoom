// Edits of Scarlet's `Grade`, the parameters of a clip's `grade` effects. Every function gives a grade the schema
// takes, keeps what it was not asked to change, and leaves out a setting put back to neutral. The limits are read
// from the schema, so they move with the engine. Nothing here draws a colour: the engine does.
import { Grade, gradeMaskBox, type Effect, type GradeMask } from '@scarlet/timeline';
import { clamp, type NumberSpec } from './numbers';

const shape = Grade.shape;
const hueBand = shape.hues.unwrap().element.shape;
const qualifierShape = shape.qualifier.unwrap().innerType().shape;
const maskShape = shape.mask.unwrap().innerType().shape;

export const MAX_BANDS = shape.hues.unwrap()._def.maxLength!.value;
export const MAX_POINTS = shape.curves.unwrap().shape.rgb.unwrap().innerType()._def.maxLength!
  .value;

type Bounded = { minValue: number | null; maxValue: number | null };
const limit = (bounds: Bounded, step: number, fallback: number): NumberSpec => ({
  min: bounds.minValue!,
  max: bounds.maxValue!,
  step,
  fallback,
});

export const LIMITS = {
  exposure: limit(shape.exposure.unwrap(), 0.05, 0),
  warmth: limit(shape.warmth.unwrap(), 0.02, 0),
  tint: limit(shape.tint.unwrap(), 0.02, 0),
  contrast: limit(shape.contrast.unwrap(), 0.02, 1),
  saturation: limit(shape.saturation.unwrap(), 0.02, 1),
  shadowRolloff: limit(shape.shadowRolloff.unwrap(), 0.05, 0),
  mix: limit(shape.mix.unwrap(), 0.01, 1),
  bandHue: limit(hueBand.hue, 1, 0),
  bandWidth: limit(hueBand.width, 1, 30),
  bandShift: limit(hueBand.shift.unwrap(), 1, 0),
  bandSaturation: limit(hueBand.saturation.unwrap(), 0.02, 1),
  bandLuminance: limit(hueBand.luminance.unwrap(), 0.01, 0),
  bandSoftness: limit(hueBand.softness.unwrap(), 0.01, 0.2),
  qualifierHue: limit(qualifierShape.hue.unwrap(), 1, 0),
  qualifierWidth: limit(qualifierShape.width.unwrap(), 1, 30),
  qualifierSoftness: limit(qualifierShape.softness.unwrap(), 0.01, 0.2),
  feather: limit(maskShape.feather.unwrap(), 0.01, 0.2),
} satisfies Record<string, NumberSpec>;

export type Scalar =
  'exposure' | 'warmth' | 'tint' | 'contrast' | 'saturation' | 'shadowRolloff' | 'mix';

const round = (value: number) => Math.round(value * 10000) / 10000;
const held = (value: number, range: NumberSpec) => round(clamp(value, range));
const UNIT: NumberSpec = { min: 0, max: 1, step: 0.01, fallback: 0 };

/** `object` with `key` set, or without it when `value` is undefined. */
function put<T extends object, K extends keyof T>(object: T, key: K, value: T[K] | undefined): T {
  const next = { ...object };
  if (value === undefined) delete next[key];
  else next[key] = value;
  return next;
}

// Layers: a clip can carry several grades, applied in order.

export interface GradeLayer {
  /** Its place in the clip's effects, as the assistant's `replaceGradeIndex` counts. */
  at: number;
  effect: Effect;
  grade: Grade;
}

export const gradeLayers = (effects: readonly Effect[]): GradeLayer[] =>
  effects.flatMap((effect, at) =>
    // The timeline schema refuses a `grade` effect whose parameters are not a Grade.
    effect.type === 'grade' ? [{ at, effect, grade: effect.params as Grade }] : []
  );

const isEmpty = (grade: Grade) => Object.values(grade).every((value) => value === undefined);
const asEffect = (grade: Grade): Effect => ({ type: 'grade', params: grade, enabled: true });

/** `effects` with the grade of one layer replaced, appended when it is new, or removed when null or empty. */
export function withGradeLayer(
  effects: readonly Effect[],
  layer: number,
  grade: Grade | null
): Effect[] {
  const at = gradeLayers(effects)[layer]?.at;
  const next = grade && !isEmpty(grade) ? asEffect(grade) : null;
  if (at === undefined) return next ? [...effects, next] : [...effects];
  return effects.flatMap((effect, i) => (i !== at ? [effect] : next ? [next] : []));
}

export function setLayerEnabled(
  effects: readonly Effect[],
  layer: number,
  enabled: boolean
): Effect[] {
  const at = gradeLayers(effects)[layer]?.at;
  return effects.map((effect, i) => (i === at ? { ...effect, enabled } : effect));
}

/** `effects` with its grades replaced by copies of `grades`, where its first grade was; its other effects stay. */
export function pasteGrades(effects: readonly Effect[], grades: readonly Effect[]): Effect[] {
  const first = effects.findIndex((e) => e.type === 'grade');
  const rest = effects.filter((e) => e.type !== 'grade');
  const at = first < 0 ? rest.length : first;
  return [...rest.slice(0, at), ...structuredClone([...grades]), ...rest.slice(at)];
}

/**
 * The effects to draw a still with while `layer` is being set. With `matte`, the layer shows its selection and what
 * would be applied over it is left off; a matte is never saved by the page.
 */
export function previewEffects(
  effects: readonly Effect[],
  layer: number,
  grade: Grade,
  matte: boolean
): Effect[] {
  if (!matte) return withGradeLayer(effects, layer, grade);
  const at = gradeLayers(effects)[layer]?.at ?? effects.length;
  return [...effects.slice(0, at), asEffect({ ...grade, matte: true })];
}

export function setScalar(grade: Grade, key: Scalar, value: number): Grade {
  const range = LIMITS[key];
  const next = held(value, range);
  return put(grade, key, next === range.fallback ? undefined : next);
}

// Wheels: a triple is a level for all three channels and a push toward one hue, which adds nothing to the level.

export type TripleKey =
  'lift' | 'gamma' | 'gain' | 'offset' | 'shadows' | 'midtones' | 'highlights';

export interface Wheel {
  key: TripleKey;
  label: string;
  /** The value of each channel at rest. */
  base: number;
  /** How far the puck at the rim moves its channel. */
  full: number;
  range: NumberSpec;
}

const wheel = (key: TripleKey, label: string, base: number, full: number): Wheel => ({
  key,
  label,
  base,
  full,
  range: limit(shape[key].unwrap().element, 0.005, base),
});

export const WHEELS: readonly Wheel[] = [
  wheel('lift', 'Lift', 0, 0.25),
  wheel('gamma', 'Gamma', 1, 0.5),
  wheel('gain', 'Gain', 1, 0.5),
  wheel('offset', 'Offset', 0, 0.25),
  wheel('shadows', 'Shadows', 0, 0.25),
  wheel('midtones', 'Midtones', 0, 0.25),
  wheel('highlights', 'Highlights', 0, 0.25),
];

/** A puck in the unit disc (red to the right, angles as hues) and the level as an offset from rest. */
export interface WheelPosition {
  x: number;
  y: number;
  master: number;
}

/** Red, green and blue on the circle, a third of a turn apart. */
const SIN_60 = Math.sqrt(3) / 2;
const AXES = [
  { x: 1, y: 0 },
  { x: -0.5, y: SIN_60 },
  { x: -0.5, y: -SIN_60 },
];

export function tripleToWheel(triple: readonly number[], { base, full }: Wheel): WheelPosition {
  const offsets = AXES.map((_, i) => triple[i]! - base);
  const master = (offsets[0]! + offsets[1]! + offsets[2]!) / 3;
  const push = (axis: 'x' | 'y') =>
    AXES.reduce((sum, a, i) => sum + (offsets[i]! - master) * a[axis], 0) * (2 / 3 / full);
  return { x: push('x'), y: push('y'), master };
}

export const wheelToTriple = (
  { x, y, master }: WheelPosition,
  { base, full, range }: Wheel
): number[] => AXES.map((a) => held(base + master + full * (x * a.x + y * a.y), range));

export function setTriple(grade: Grade, key: TripleKey, triple: readonly number[]): Grade {
  const { base, range } = WHEELS.find((w) => w.key === key)!;
  const next = triple.map((v) => held(v, range));
  return put(grade, key, next.every((v) => v === base) ? undefined : next);
}

// Curves: points with rising inputs; black and white are implied unless an end point says otherwise.

export type CurveChannel = 'rgb' | 'red' | 'green' | 'blue';

/** The closest two inputs the page places. */
const GAP = 0.001;

export const curvePoints = (grade: Grade, channel: CurveChannel): number[][] =>
  grade.curves?.[channel] ?? [];

export function addPoint(points: number[][], x: number, y: number): number[][] {
  const at = held(x, UNIT);
  if (points.length >= MAX_POINTS || points.some((p) => Math.abs(p[0]! - at) < GAP)) return points;
  return [...points, [at, held(y, UNIT)]].sort((a, b) => a[0]! - b[0]!);
}

export function movePoint(points: number[][], index: number, x: number, y: number): number[][] {
  const low = index > 0 ? points[index - 1]![0]! + GAP : 0;
  const high = index < points.length - 1 ? points[index + 1]![0]! - GAP : 1;
  // Neighbours placed closer than this page does leave no room to move sideways.
  const at = low > high ? points[index]![0]! : held(x, { ...UNIT, min: low, max: high });
  return points.map((p, i) => (i === index ? [at, held(y, UNIT)] : p));
}

export const removePoint = (points: number[][], index: number): number[][] =>
  points.filter((_, i) => i !== index);

/** A point on the curve as it is, halfway along its widest stretch. */
export function freePoint(points: number[][]): [number, number] {
  const nodes = [...points];
  if (!nodes.length || nodes[0]![0]! > 0) nodes.unshift([0, 0]);
  if (nodes[nodes.length - 1]![0]! < 1) nodes.push([1, 1]);
  let widest = 1;
  for (let i = 2; i < nodes.length; i++) {
    if (nodes[i]![0]! - nodes[i - 1]![0]! > nodes[widest]![0]! - nodes[widest - 1]![0]!) widest = i;
  }
  const [a, b] = [nodes[widest - 1]!, nodes[widest]!];
  return [round((a[0]! + b[0]!) / 2), round((a[1]! + b[1]!) / 2)];
}

export function setCurve(grade: Grade, channel: CurveChannel, points: number[][]): Grade {
  const curves = put(grade.curves ?? {}, channel, points.length ? points : undefined);
  return put(grade, 'curves', Object.keys(curves).length ? curves : undefined);
}

// Hue bands.

export type HueBand = NonNullable<Grade['hues']>[number];

const BAND_LIMITS: Record<keyof HueBand, NumberSpec> = {
  hue: LIMITS.bandHue,
  width: LIMITS.bandWidth,
  shift: LIMITS.bandShift,
  saturation: LIMITS.bandSaturation,
  luminance: LIMITS.bandLuminance,
  softness: LIMITS.bandSoftness,
};

const withBands = (grade: Grade, bands: HueBand[]): Grade =>
  put(grade, 'hues', bands.length ? bands : undefined);

export function addBand(grade: Grade): Grade {
  const bands = grade.hues ?? [];
  if (bands.length >= MAX_BANDS) return grade;
  return withBands(grade, [
    ...bands,
    { hue: LIMITS.bandHue.fallback, width: LIMITS.bandWidth.fallback },
  ]);
}

export function setBand(grade: Grade, index: number, change: Partial<HueBand>): Grade {
  const bounded = Object.fromEntries(
    Object.entries(change).map(([key, value]) => [
      key,
      held(value, BAND_LIMITS[key as keyof HueBand]),
    ])
  );
  return withBands(
    grade,
    (grade.hues ?? []).map((band, i) => (i === index ? { ...band, ...bounded } : band))
  );
}

export const removeBand = (grade: Grade, index: number): Grade =>
  withBands(
    grade,
    (grade.hues ?? []).filter((_, i) => i !== index)
  );

// Qualifier: which colours the grade reaches.

export type Qualifier = NonNullable<Grade['qualifier']>;
export type RangeKey = 'saturation' | 'luma';

/** Change the selection, a key given as undefined taking it off. With nothing left to select by, it goes. */
export function setQualifier(grade: Grade, change: Partial<Qualifier> | null): Grade {
  if (!change) return put(grade, 'qualifier', undefined);
  const merged: Qualifier = { ...grade.qualifier, ...change };
  for (const key of Object.keys(merged) as (keyof Qualifier)[]) {
    if (merged[key] === undefined) delete merged[key];
  }
  if (merged.hue !== undefined) {
    merged.hue = held(merged.hue, LIMITS.qualifierHue);
    merged.width = held(merged.width ?? LIMITS.qualifierWidth.fallback, LIMITS.qualifierWidth);
  } else delete merged.width;
  if (merged.softness !== undefined)
    merged.softness = held(merged.softness, LIMITS.qualifierSoftness);
  if (!merged.invert) delete merged.invert;
  const selects = merged.hue !== undefined || merged.saturation || merged.luma;
  return put(grade, 'qualifier', selects ? merged : undefined);
}

/** Set one end of a range (0 the lower, 1 the upper); the other end makes way. */
export function setRange(grade: Grade, key: RangeKey, end: 0 | 1, value: number): Grade {
  let [low, high] = grade.qualifier?.[key] ?? [0, 1];
  if (end === 0) {
    low = held(value, { ...UNIT, max: 1 - GAP });
    high = Math.max(high!, round(low + GAP));
  } else {
    high = held(value, { ...UNIT, min: GAP });
    low = Math.min(low!, round(high - GAP));
  }
  return setQualifier(grade, { [key]: [low, high] });
}

// The window: a box or an ellipse in fractions of the camera's picture, still or keyed in source seconds.

const START_BOX = [0.25, 0.25, 0.75, 0.75];
/** The narrowest window the page makes. */
const MIN_SIDE = 0.01;

export const withMask = (grade: Grade): Grade =>
  grade.mask ? grade : { ...grade, mask: { box: [...START_BOX], shape: 'ellipse' } };

export const withoutMask = (grade: Grade): Grade => put(grade, 'mask', undefined);

export function setMask(
  grade: Grade,
  change: Pick<GradeMask, 'shape' | 'feather' | 'invert'>
): Grade {
  if (!grade.mask) return grade;
  const mask = { ...grade.mask, ...change };
  if (mask.feather !== undefined) mask.feather = held(mask.feather, LIMITS.feather);
  return { ...grade, mask };
}

/** Set one edge of the still window (0 left, 1 top, 2 right, 3 bottom); the opposite edge makes way. */
export function setBox(grade: Grade, edge: 0 | 1 | 2 | 3, value: number): Grade {
  if (!grade.mask) return grade;
  const box = [...(grade.mask.box ?? START_BOX)];
  if (edge < 2) {
    box[edge] = held(value, { ...UNIT, max: 1 - MIN_SIDE });
    box[edge + 2] = Math.max(box[edge + 2]!, round(box[edge]! + MIN_SIDE));
  } else {
    box[edge] = held(value, { ...UNIT, min: MIN_SIDE });
    box[edge - 2] = Math.min(box[edge - 2]!, round(box[edge]! - MIN_SIDE));
  }
  return { ...grade, mask: { ...grade.mask, box } };
}

/** Keep the window where it was at `time`, in source seconds, and drop its keys. */
export function stopTracking(grade: Grade, time: number): Grade {
  if (!grade.mask?.keyframes?.length) return grade;
  const box = gradeMaskBox(grade.mask, time).map(round);
  return { ...grade, mask: put({ ...grade.mask, box }, 'keyframes', undefined) };
}

/** Grades with each tracked window left where it begins, for a clip that plays no recording to follow. */
export const untracked = (grades: readonly Effect[]): Effect[] =>
  gradeLayers(grades).map(({ effect, grade }) => {
    const first = grade.mask?.keyframes?.[0];
    return first ? { ...effect, params: { ...stopTracking(grade, first.time) } } : effect;
  });
