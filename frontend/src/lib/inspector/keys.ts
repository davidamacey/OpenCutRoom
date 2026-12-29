// A key's curve as bezier handles, and the mask's keys. The curve itself is the engine's `eased`; nothing here eases.
import {
  ClipMask,
  eased,
  type CubicBezier,
  type KeyframeEase,
  type Timeline,
  type TimelineOp,
  type TransformKeyframe,
} from '@scarlet/timeline';
import { keyAt, lookOps, motionKeys, placed } from './ops';
import type { LookClip } from './targets';

/** Where the handles start when a preset is made into a bezier: CSS's points for its names, else a straight line. */
const STARTS: Partial<Record<string, CubicBezier>> = {
  easeIn: [0.42, 0, 1, 1],
  easeOut: [0, 0, 0.58, 1],
  easeInOut: [0.42, 0, 0.58, 1],
};

export const bezierFrom = (ease: KeyframeEase): CubicBezier =>
  Array.isArray(ease) ? ease : (STARTS[ease] ?? [0.25, 0.25, 0.75, 0.75]);

const within = (v: number, min: number, max: number) =>
  Math.round(Math.min(max, Math.max(min, v)) * 1000) / 1000;

/** `bezier` with handle 0 or 1 at (x, y), held inside what the engine takes. */
export function moveHandle(bezier: CubicBezier, handle: 0 | 1, x: number, y: number): CubicBezier {
  const next: CubicBezier = [...bezier];
  next[handle * 2] = within(x, 0, 1);
  next[handle * 2 + 1] = within(y, -2, 3);
  return next;
}

/** The curve as points `[time, value]`, `steps` apart, both 0 to 1 (a bezier may overshoot). */
export const curveSamples = (ease: KeyframeEase, steps = 50): [number, number][] =>
  Array.from({ length: steps + 1 }, (_, i) => [i / steps, eased(ease, i / steps)]);

export type MaskValues = Omit<ClipMask, 'shape' | 'invert'>;
type MaskProp = keyof MaskValues;

export const maskKeys = (clip: LookClip): TransformKeyframe[] =>
  (clip.keyframes ?? []).filter((k) => k.mask);

/** The values a key that leaves one out stands for: the clip's mask, else what the render takes. */
function stillMask(clip: LookClip): Required<MaskValues> {
  const mask = ClipMask.parse(clip.mask ?? {});
  return {
    progress: mask.progress ?? 1,
    angle: mask.angle ?? 0,
    centerX: mask.centerX ?? 0.5,
    centerY: mask.centerY ?? 0.5,
    radius: mask.radius ?? mask.progress ?? 1,
    x: mask.x ?? 0.5,
    y: mask.y ?? 0.5,
    width: mask.width ?? 1,
    height: mask.height ?? 1,
    cornerRadius: mask.cornerRadius ?? 0,
    feather: mask.feather,
  };
}

/** The mask `time` seconds into the clip, its keys moving it as the render does. */
export function maskAt(clip: LookClip, time: number): Required<MaskValues> {
  const still = stillMask(clip);
  const keys = maskKeys(clip);
  if (!keys.length) return still;
  const next = keys.findIndex((k) => k.time >= time);
  const to = keys[next < 0 ? keys.length - 1 : next]!;
  const from = next > 0 ? keys[next - 1]! : to;
  const share = from === to ? 0 : eased(from.ease, (time - from.time) / (to.time - from.time));
  const at = { ...still };
  for (const prop of Object.keys(still) as MaskProp[]) {
    const a = from.mask![prop] ?? still[prop];
    at[prop] = a + ((to.mask![prop] ?? still[prop]) - a) * share;
  }
  return at;
}

/** The settings each shape reads; a key holds these. */
const SHAPE_PROPS: Record<ClipMask['shape'], MaskProp[]> = {
  linear: ['progress', 'angle', 'feather'],
  circle: ['centerX', 'centerY', 'radius', 'feather'],
  rect: ['x', 'y', 'width', 'height', 'cornerRadius', 'feather'],
};

/** Keep the mask at `time` as a keyframe, `change` applied to it. */
export function maskKeyOps(
  timeline: Timeline,
  clipId: string,
  time: number,
  change: Partial<MaskValues> = {}
): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    if (!clip.mask) return {};
    const existing = keyAt(clip.keyframes ?? [], time);
    const now = maskAt(clip, time);
    const mask = Object.fromEntries(SHAPE_PROPS[clip.mask.shape].map((p) => [p, now[p]]));
    const key: TransformKeyframe = {
      time,
      transform: existing?.transform ?? {},
      ease: existing?.ease ?? 'easeInOut',
      mask: { ...mask, ...change },
    };
    return { keyframes: placed(clip.keyframes ?? [], time, key) };
  });
}

/** The clip's keys without any mask in them: keys that only moved the mask go. */
export function withoutMaskKeys(clip: LookClip): TransformKeyframe[] | undefined {
  const keys = motionKeys(clip).map((k) => {
    const key = { ...k };
    delete key.mask;
    return key;
  });
  return keys.length ? keys : undefined;
}

export function removeMaskKeyOps(timeline: Timeline, clipId: string, time: number): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    const found = keyAt(clip.keyframes ?? [], time);
    if (!found) return {};
    const rest = { ...found };
    delete rest.mask;
    const keeps = Object.keys(rest.transform).length > 0;
    const keys = placed(clip.keyframes ?? [], time, keeps ? rest : undefined);
    return { keyframes: keys.length ? keys : undefined };
  });
}
