// The bounds of every number the inspector takes. Schema limits come from Scarlet's timelineSchema.ts; where the
// schema sets none, the bound only keeps a slider usable.

export interface NumberSpec {
  min: number;
  max: number;
  step: number;
  fallback: number;
}

const spec = (min: number, max: number, step: number, fallback: number): NumberSpec => ({
  min,
  max,
  step,
  fallback,
});

/** The quietest level the volume slider shows; below it a clip is muted. */
export const SILENT_DB = -60;

export const RANGES = {
  volumeDb: spec(SILENT_DB, 12, 0.5, 0),
  /** VolumeKeyframe.db */
  levelDb: spec(-96, 24, 0.5, 0),
  fade: spec(0, 10, 0.1, 0),
  loudness: spec(-70, -5, 0.5, -14),
  duckDb: spec(-60, 0, 1, -18),
  position: spec(-2, 2, 0.01, 0),
  scale: spec(0.05, 10, 0.01, 1),
  rotation: spec(-360, 360, 1, 0),
  crop: spec(0, 0.95, 0.01, 0),
  corner: spec(0, 0.5, 0.01, 0),
  opacity: spec(0, 1, 0.01, 1),
  /** Opacity as the inspector shows it: see `toPercent`. */
  percent: spec(0, 100, 1, 100),
  /** SpeedKeyframe.speed */
  speed: spec(0.1, 32, 0.05, 1),
  /** Transition.duration */
  transition: spec(0.1, 10, 0.1, 0.5),
  /** How far the sound cuts from the picture at a J or L cut (the engine takes 0 to 5 s). */
  splitJoin: spec(0, 5, 0.1, 0.5),
  /** SphericalCameraPose: `yaw` and `roll`, `pitch` and `fov`. */
  sphereTurn: spec(-180, 180, 1, 0),
  spherePitch: spec(-90, 90, 1, 0),
  sphereFov: spec(1, 170, 1, 90),
} satisfies Record<string, NumberSpec>;

/** A share from 0 to 1, as the whole percentage shown. */
export const toPercent = (share: number): number => Math.round(share * 100);
/** A typed percentage back as the share the engine keeps. */
export const fromPercent = (percent: number): number => percent / 100;

/** `value` inside the spec, or its fallback when it is not a number. */
export function clamp(value: number, range: NumberSpec): number {
  if (!Number.isFinite(value)) return range.fallback;
  return Math.min(range.max, Math.max(range.min, value));
}

/** A clip's linear `volume` as the dB shown; anything at or under `SILENT_DB` reads as that. */
export function dbFromGain(gain: number): number {
  if (gain <= 0) return SILENT_DB;
  return Math.max(SILENT_DB, Math.round(200 * Math.log10(gain)) / 10);
}

/** The linear gain for a level in dB; the bottom of the range is silence. */
export function gainFromDb(db: number): number {
  const held = clamp(db, RANGES.volumeDb);
  return held <= SILENT_DB ? 0 : Math.round(10 ** (held / 20) * 10000) / 10000;
}
