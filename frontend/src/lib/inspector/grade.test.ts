import { Effect, Grade, gradeMaskBox } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  addBand,
  addPoint,
  freePoint,
  gradeLayers,
  LIMITS,
  MAX_BANDS,
  MAX_POINTS,
  movePoint,
  pasteGrades,
  previewEffects,
  removeBand,
  removePoint,
  setBand,
  setBox,
  setCurve,
  setQualifier,
  setRange,
  setScalar,
  setTriple,
  stopTracking,
  tripleToWheel,
  untracked,
  WHEELS,
  wheelToTriple,
  withGradeLayer,
  withMask,
} from './grade';

const effect = (type: string, params: Record<string, unknown> = {}, enabled = true) =>
  Effect.parse({ type, params, enabled });

const valid = (grade: unknown) => {
  const checked = Grade.safeParse(grade);
  expect(checked.error?.issues ?? []).toEqual([]);
  return checked.data as Grade;
};

/** A grade with every field the schema has, as the assistant could write it. */
const FULL = valid({
  exposure: 0.35,
  warmth: -0.2,
  tint: 0.05,
  contrast: 1.15,
  saturation: 0.9,
  shadowRolloff: 0.4,
  lift: [0.01, -0.02, 0.03],
  gamma: [1.1, 0.95, 1],
  gain: [0.9, 1.05, 1.2],
  offset: [0, 0.015, -0.01],
  shadows: [0.02, 0, 0],
  midtones: [0, 0.03, 0],
  highlights: [0, 0, -0.04],
  curves: {
    rgb: [
      [0, 0.05],
      [0.5, 0.55],
    ],
    blue: [[0.3, 0.2]],
  },
  hues: [{ hue: 210, width: 25, shift: -8, saturation: 1.2, luminance: -0.1, softness: 0.3 }],
  mix: 0.8,
  mask: {
    keyframes: [
      { time: 10, box: [0.1, 0.1, 0.4, 0.5] },
      { time: 12, box: [0.3, 0.2, 0.6, 0.6] },
    ],
    shape: 'rect',
    feather: 0.1,
    invert: true,
  },
  qualifier: { hue: 25, width: 20, saturation: [0.2, 0.9], luma: [0.1, 1], softness: 0.25 },
  matte: false,
});

describe('limits', () => {
  it('come from the engine’s own schema', () => {
    expect([LIMITS.exposure.min, LIMITS.exposure.max]).toEqual([-3, 3]);
    expect([LIMITS.contrast.min, LIMITS.contrast.max]).toEqual([0, 3]);
    expect([LIMITS.bandWidth.min, LIMITS.bandWidth.max]).toEqual([0.1, 180]);
    expect([LIMITS.bandShift.min, LIMITS.bandShift.max]).toEqual([-180, 180]);
    const gamma = WHEELS.find((w) => w.key === 'gamma')!;
    expect([gamma.range.min, gamma.range.max, gamma.range.fallback]).toEqual([0.1, 4, 1]);
    const lift = WHEELS.find((w) => w.key === 'lift')!;
    expect([lift.range.min, lift.range.max, lift.range.fallback]).toEqual([-1, 1, 0]);
    expect([MAX_BANDS, MAX_POINTS]).toEqual([24, 32]);
  });
});

describe('grade layers', () => {
  const effects = [
    effect('lut', { file: 'w' }),
    effect('grade', { exposure: 1 }),
    effect('blur', { sigma: 3 }),
    effect('grade', { tint: 0.2 }, false),
  ];

  it('finds each grade with its place in the clip’s effects', () => {
    expect(gradeLayers(effects).map((l) => [l.at, l.grade])).toEqual([
      [1, { exposure: 1 }],
      [3, { tint: 0.2 }],
    ]);
  });

  it('changes one layer and leaves every other effect as it was', () => {
    const next = withGradeLayer(effects, 1, { tint: 0.5 });
    expect(next).toEqual([...effects.slice(0, 3), effect('grade', { tint: 0.5 })]);
  });

  it('appends a layer that is not there yet', () => {
    expect(withGradeLayer(effects, 2, { warmth: 0.1 })).toEqual([
      ...effects,
      effect('grade', { warmth: 0.1 }),
    ]);
  });

  it('removes the effect on reset or when nothing is left in it', () => {
    expect(withGradeLayer(effects, 0, null)).toEqual([effects[0], effects[2], effects[3]]);
    expect(withGradeLayer(effects, 0, {})).toEqual([effects[0], effects[2], effects[3]]);
    expect(withGradeLayer(effects, 2, {})).toEqual(effects);
  });

  it('pastes a grade in place of the clip’s grades and keeps its other effects', () => {
    const copied = [effect('grade', { saturation: 0 }), effect('grade', { mix: 0.5 }, false)];
    expect(pasteGrades(effects, copied)).toEqual([effects[0], ...copied, effects[2]]);
    const bare = [effect('blur', { sigma: 1 })];
    expect(pasteGrades(bare, copied)).toEqual([...bare, ...copied]);
  });

  it('does not share parameters between a pasted clip and the copy', () => {
    const copied = [effect('grade', { lift: [0.1, 0, 0] })];
    const pasted = pasteGrades([], copied);
    (pasted[0]!.params.lift as number[])[0] = 1;
    expect(copied[0]!.params.lift).toEqual([0.1, 0, 0]);
  });

  it('shows a selection in the preview only, with nothing drawn over it', () => {
    const shown = previewEffects(effects, 0, { qualifier: { luma: [0, 0.5] } }, true);
    expect(shown).toEqual([
      effects[0],
      effect('grade', { qualifier: { luma: [0, 0.5] }, matte: true }),
    ]);
    expect(previewEffects(effects, 0, { exposure: 2 }, false)).toEqual(
      withGradeLayer(effects, 0, { exposure: 2 })
    );
  });
});

describe('values', () => {
  it('leaves out a setting put back to neutral and keeps the rest', () => {
    expect(setScalar(FULL, 'exposure', 0)).toEqual({ ...FULL, exposure: undefined });
    expect('exposure' in setScalar(FULL, 'exposure', 0)).toBe(false);
    expect('contrast' in setScalar(FULL, 'contrast', 1)).toBe(false);
    expect(setScalar(FULL, 'contrast', 1.5)).toEqual({ ...FULL, contrast: 1.5 });
  });

  it('holds a value inside the schema’s bounds', () => {
    expect(valid(setScalar({}, 'exposure', 9)).exposure).toBe(3);
    expect(valid(setScalar({}, 'mix', -1)).mix).toBe(0);
  });
});

describe('wheels', () => {
  it('reads any triple as a puck and a level and gives the same triple back', () => {
    for (const wheel of WHEELS) {
      const triple = FULL[wheel.key]!;
      const at = tripleToWheel(triple, wheel);
      const back = wheelToTriple(at, wheel);
      back.forEach((v, i) => expect(v).toBeCloseTo(triple[i]!, 3));
    }
  });

  it('pushes toward the hue of the puck and takes from the others, the level unchanged', () => {
    const gain = WHEELS.find((w) => w.key === 'gain')!;
    const red = wheelToTriple({ x: 1, y: 0, master: 0 }, gain);
    expect(red).toEqual([1.5, 0.75, 0.75]);
  });

  it('keeps every channel within the schema at the rim with a high level', () => {
    for (const wheel of WHEELS) {
      for (const master of [-10, 10]) {
        valid(setTriple({}, wheel.key, wheelToTriple({ x: -0.6, y: 0.8, master }, wheel)));
      }
    }
  });

  it('leaves out a wheel at rest', () => {
    expect(setTriple(FULL, 'gain', [1, 1, 1])).not.toHaveProperty('gain');
    expect(setTriple(FULL, 'lift', [0, 0, 0])).not.toHaveProperty('lift');
    expect(setTriple({}, 'gamma', [0, 0, 0]).gamma).toEqual([0.1, 0.1, 0.1]);
  });
});

describe('curves', () => {
  it('adds, moves and removes points that stay in order', () => {
    let points = addPoint([], 0.5, 0.6);
    points = addPoint(points, 0.25, 0.2);
    expect(points).toEqual([
      [0.25, 0.2],
      [0.5, 0.6],
    ]);
    // Past its neighbour, a point stops just short of it.
    const moved = movePoint(points, 0, 0.9, 2);
    expect(moved[0]![0]).toBeLessThan(0.5);
    expect(moved[0]![1]).toBe(1);
    valid(setCurve({}, 'red', moved));
    expect(removePoint(moved, 0)).toEqual([[0.5, 0.6]]);
  });

  it('adds no point on top of another or past the schema’s count', () => {
    const points = addPoint([], 0.5, 0.5);
    expect(addPoint(points, 0.5, 0.9)).toEqual(points);
    let full: number[][] = [];
    for (let i = 0; i < 40; i++) full = addPoint(full, i / 40, 0.5);
    expect(full).toHaveLength(32);
    valid(setCurve({}, 'rgb', full));
  });

  it('offers a free point on the curve, in its widest stretch', () => {
    expect(freePoint([])).toEqual([0.5, 0.5]);
    const [x, y] = freePoint([[0.8, 0.4]]);
    expect([x, y]).toEqual([0.4, 0.2]);
  });

  it('drops an emptied channel, and the curves with the last one', () => {
    const one = setCurve(FULL, 'blue', []);
    expect(one.curves).toEqual({ rgb: FULL.curves!.rgb });
    expect(setCurve(one, 'rgb', [])).not.toHaveProperty('curves');
  });
});

describe('hue bands', () => {
  it('adds, changes and removes a band', () => {
    let grade = addBand({});
    grade = setBand(grade, 0, { hue: 400, shift: 10 });
    expect(valid(grade).hues).toEqual([{ hue: 360, width: 30, shift: 10 }]);
    expect(removeBand(grade, 0)).toEqual({});
  });

  it('stops at the schema’s count', () => {
    let grade: Grade = {};
    for (let i = 0; i < 30; i++) grade = addBand(grade);
    expect(valid(grade).hues).toHaveLength(24);
  });
});

describe('qualifier', () => {
  it('writes hue and width together and ranges in order', () => {
    let grade = setQualifier({}, { hue: 120, width: 500 });
    grade = setRange(grade, 'saturation', 0, 0.8);
    grade = setRange(grade, 'saturation', 1, 0.2);
    const { qualifier } = valid(grade);
    expect(qualifier).toMatchObject({ hue: 120, width: 180 });
    expect(qualifier!.saturation![0]).toBeLessThan(qualifier!.saturation![1]!);
    valid(setRange(grade, 'saturation', 0, 1));
  });

  it('goes away with its last selector', () => {
    const grade = setQualifier({}, { hue: 10, width: 20 });
    expect(setQualifier(grade, { hue: undefined, width: undefined })).not.toHaveProperty(
      'qualifier'
    );
    expect(setQualifier(grade, null)).not.toHaveProperty('qualifier');
  });
});

describe('window', () => {
  it('keeps a box inside the picture with some width and height', () => {
    const grade = setBox(withMask({}), 0, 2);
    expect(valid(grade).mask!.box![0]).toBeLessThan(valid(grade).mask!.box![2]!);
    valid(setBox(grade, 3, -1));
  });

  it('stops tracking with the box the window had at that moment', () => {
    const still = stopTracking(FULL, 11);
    expect(valid(still).mask).toEqual({
      box: gradeMaskBox(FULL.mask!, 11).map((v) => Math.round(v * 10000) / 10000),
      shape: 'rect',
      feather: 0.1,
      invert: true,
    });
  });
});

describe('untracked', () => {
  it('leaves a tracked window where it begins, for a clip that follows no recording', () => {
    const tracked = effect('grade', FULL);
    const [still] = untracked([tracked]);
    const { mask, ...rest } = still!.params as Grade;
    const { mask: was, ...same } = FULL;
    expect(was!.keyframes!.length).toBeGreaterThan(1);
    expect(mask!.keyframes).toBeUndefined();
    const start = gradeMaskBox(was!, was!.keyframes![0]!.time);
    mask!.box!.forEach((edge, i) => expect(edge).toBeCloseTo(start[i]!, 3));
    expect(rest).toEqual(same);
    const plain = effect('grade', { exposure: 0.2 }, false);
    expect(untracked([plain])).toEqual([plain]);
  });
});
