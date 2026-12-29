// The inspector's edits as timeline ops. Each takes the timeline it applies to and returns nothing to do when the clip
// is gone or nothing changes.
import {
  BUILTIN_TRANSITIONS,
  clipEnd,
  eased,
  effectValueAt,
  KEYABLE_EFFECT_PARAMS,
  opacityAt,
  Transform,
  volumeDbAt,
  type AdjustmentClip,
  type Effect,
  type EffectKeyframe,
  type MediaClip,
  type OpacityKeyframe,
  type ProposedOp,
  type Timeline,
  type TimelineOp,
  type Transition,
  type TransformKeyframe,
  type TransitionType,
} from '@scarlet/timeline';
import { updateOps } from '#lib/timeline/patch.js';
import { findEffect, paramValue, withEffect, type EffectParam } from './effects';
import { clamp, gainFromDb, RANGES } from './numbers';
import { lookClip, mediaClip, type LookClip } from './targets';

/** Change one media clip: `change` gives the fields that differ, `undefined` taking a field off. */
export function clipOps(
  timeline: Timeline,
  clipId: string,
  change: (clip: MediaClip) => Partial<MediaClip>
): TimelineOp[] {
  const found = mediaClip(timeline, clipId);
  if (!found) return [];
  return updateOps(found.clip, { ...found.clip, ...change(found.clip) });
}

/** What footage and an adjustment clip both carry. */
type Look = Partial<
  Pick<
    AdjustmentClip,
    | 'enabled'
    | 'opacity'
    | 'opacityKeyframes'
    | 'effects'
    | 'transform'
    | 'mask'
    | 'keyframes'
    | 'blendMode'
  >
>;

/** Change the look of one footage or adjustment clip. */
export function lookOps(
  timeline: Timeline,
  clipId: string,
  change: (clip: LookClip) => Look
): TimelineOp[] {
  const found = lookClip(timeline, clipId);
  if (!found) return [];
  return updateOps(found.clip, { ...found.clip, ...change(found.clip) });
}

export const volumeOps = (timeline: Timeline, clipId: string, db: number): TimelineOp[] =>
  clipOps(timeline, clipId, () => ({ volume: gainFromDb(db) }));

/** `level`: the gain an unmuted clip gets. */
export const muteOps = (
  timeline: Timeline,
  clipId: string,
  muted: boolean,
  level = 1
): TimelineOp[] => clipOps(timeline, clipId, () => ({ volume: muted ? 0 : level }));

export type FadeField = 'audioFadeIn' | 'audioFadeOut' | 'videoFadeIn' | 'videoFadeOut';

/** A fade is no longer than its clip. */
export function fadeOps(
  timeline: Timeline,
  clipId: string,
  field: FadeField,
  seconds: number
): TimelineOp[] {
  return clipOps(timeline, clipId, (clip) => ({
    [field]: Math.min(clamp(seconds, RANGES.fade), clipEnd(clip) - clip.timelineIn),
  }));
}

export const effectOps = (
  timeline: Timeline,
  clipId: string,
  type: string,
  change: Record<string, unknown> | null
): TimelineOp[] =>
  lookOps(timeline, clipId, (clip) => ({ effects: withEffect(clip.effects, type, change) }));

/** The whole mix's loudness target in LUFS, with what else `loudnorm` takes; null leaves the mix as it is. */
export function mixLoudnessOps(
  timeline: Timeline,
  lufs: number | null,
  more: Record<string, number> = {}
): TimelineOp[] {
  const audioEffects: Effect[] = withEffect(
    timeline.audioEffects ?? [],
    'loudnorm',
    lufs === null ? null : { i: clamp(lufs, RANGES.loudness), ...more }
  );
  return [{ op: 'setTimeline', patch: { audioEffects } }];
}

/** Two key times this close are one key. */
const SAME_KEY = 0.02;

/** `keys` without the one at `time`, with `key` in its place when given. */
export function placed<K extends { time: number }>(keys: readonly K[], time: number, key?: K): K[] {
  const rest = keys.filter((k) => Math.abs(k.time - time) > SAME_KEY);
  return (key ? [...rest, key] : rest).sort((a, b) => a.time - b.time);
}

/** `time` is seconds from the clip's start. */
export function levelKeyOps(
  timeline: Timeline,
  clipId: string,
  time: number,
  db: number | null
): TimelineOp[] {
  return clipOps(timeline, clipId, (clip) => {
    const key =
      db === null ? undefined : { time, db: clamp(db, RANGES.levelDb), ease: 'linear' as const };
    // The engine reads an empty list as no keys; it takes no null here.
    return { volumeKeyframes: placed(clip.volumeKeyframes ?? [], time, key) };
  });
}

export const levelAt = (clip: MediaClip, time: number): number =>
  volumeDbAt(clip.volumeKeyframes, time);

export const clearLevelKeyOps = (timeline: Timeline, clipId: string): TimelineOp[] =>
  clipOps(timeline, clipId, () => ({ volumeKeyframes: [] }));

/** A key's own value at `time`: the share of the clip's opacity, so 1 on a clip without keys. */
export const opacityKeyAt = (clip: LookClip, time: number): number =>
  opacityAt({ opacity: 1, opacityKeyframes: clip.opacityKeyframes }, time);

/** A clip with no opacity keys carries no list at all: the engine takes the field off. */
const opacityKeys = (keys: OpacityKeyframe[]) => ({
  opacityKeyframes: keys.length ? keys : undefined,
});

/** Set or, with `opacity` null, remove the key at `time`; an existing key keeps its curve unless `ease` says. */
export function opacityKeyOps(
  timeline: Timeline,
  clipId: string,
  time: number,
  opacity: number | null,
  ease?: OpacityKeyframe['ease']
): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    const existing = clip.opacityKeyframes?.find((k) => Math.abs(k.time - time) <= SAME_KEY);
    const key =
      opacity === null
        ? undefined
        : {
            time,
            opacity: clamp(opacity, RANGES.opacity),
            ease: ease ?? existing?.ease ?? 'linear',
          };
    return opacityKeys(placed(clip.opacityKeyframes ?? [], time, key));
  });
}

/** Take the key at `from` to `to`, where it replaces any key already there. */
export function moveOpacityKeyOps(
  timeline: Timeline,
  clipId: string,
  from: number,
  to: number
): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    const keys = clip.opacityKeyframes ?? [];
    const key = keys.find((k) => Math.abs(k.time - from) <= SAME_KEY);
    if (!key) return {};
    return opacityKeys(placed(placed(keys, from), to, { ...key, time: to }));
  });
}

export const clearOpacityKeyOps = (timeline: Timeline, clipId: string): TimelineOp[] =>
  lookOps(timeline, clipId, () => opacityKeys([]));

/** The key at `time`, if one is there. */
export const keyAt = <K extends { time: number }>(
  keys: readonly K[],
  time: number
): K | undefined => keys.find((k) => Math.abs(k.time - time) <= SAME_KEY);

/** Whether the engine can move this setting over a clip. */
export const keyable = (type: string, param: string): boolean =>
  !!KEYABLE_EFFECT_PARAMS[type]?.includes(param);

/** A setting `time` seconds into its clip: what its keys give there, else the value set. */
export const settingAt = (effect: Effect, param: EffectParam, time: number): number =>
  clamp(effectValueAt(effect, param.key, time) ?? paramValue(effect, param), param);

/** Change one setting's keys on the clip's `type` effect. A setting left with no keys carries no list. */
function effectKeysOps(
  timeline: Timeline,
  clipId: string,
  type: string,
  param: string,
  change: (keys: EffectKeyframe[]) => EffectKeyframe[] | undefined
): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    const effect = findEffect(clip.effects, type);
    const next = effect && change(effect.keyframes?.[param] ?? []);
    if (!effect || !next) return {};
    const lists = Object.entries({ ...effect.keyframes, [param]: next }).filter(
      ([, keys]) => keys.length
    );
    const changed: Effect = { type, params: effect.params, enabled: effect.enabled };
    if (lists.length) changed.keyframes = Object.fromEntries(lists);
    return { effects: clip.effects.map((e) => (e === effect ? changed : e)) };
  });
}

/** Set or, with `value` null, remove a setting's key at `time`; an existing key keeps its curve unless `ease` says. */
export function effectKeyOps(
  timeline: Timeline,
  clipId: string,
  type: string,
  param: EffectParam,
  time: number,
  value: number | null,
  ease?: EffectKeyframe['ease']
): TimelineOp[] {
  return effectKeysOps(timeline, clipId, type, param.key, (keys) => {
    const key =
      value === null
        ? undefined
        : { time, value: clamp(value, param), ease: ease ?? keyAt(keys, time)?.ease ?? 'linear' };
    return placed(keys, time, key);
  });
}

/** Take a setting's key at `from` to `to`, where it replaces any key already there. */
export const moveEffectKeyOps = (
  timeline: Timeline,
  clipId: string,
  type: string,
  param: string,
  from: number,
  to: number
): TimelineOp[] =>
  effectKeysOps(timeline, clipId, type, param, (keys) => {
    const key = keyAt(keys, from);
    return key && placed(placed(keys, from), to, { ...key, time: to });
  });

export const transformOf = (clip: LookClip): Transform => Transform.parse(clip.transform ?? {});

const CROPS = ['cropLeft', 'cropRight', 'cropTop', 'cropBottom'] as const;
const PLACES = ['x', 'y', 'scale', 'rotation'] as const;
export type Motion = (typeof PLACES)[number] | (typeof CROPS)[number];
export type Pose = Record<Motion, number>;
const MOTIONS: readonly Motion[] = [...PLACES, ...CROPS];

/** The keys that place the picture: a key that only moves the mask is not one, as in the render. */
export const motionKeys = (clip: LookClip): TransformKeyframe[] =>
  (clip.keyframes ?? []).filter((k) => !k.mask || Object.keys(k.transform).length > 0);

export const cropKeyed = (clip: LookClip): boolean =>
  motionKeys(clip).some((k) => CROPS.some((c) => k.transform[c] !== undefined));

/** Where the clip's picture is `time` seconds in. A key that leaves a setting out holds the still one there. */
export function poseAt(clip: LookClip, time: number): Pose {
  const still = transformOf(clip);
  const keys = motionKeys(clip);
  const next = keys.findIndex((k) => k.time >= time);
  const to = keys[next < 0 ? keys.length - 1 : next];
  const from = next > 0 ? keys[next - 1]! : to;
  const share = from === to ? 0 : eased(from!.ease, (time - from!.time) / (to!.time - from!.time));
  return Object.fromEntries(
    MOTIONS.map((m) => {
      const a = from?.transform[m] ?? still[m];
      return [m, a + ((to?.transform[m] ?? still[m]) - a) * share];
    })
  ) as Pose;
}

/** Keep the picture's place at `time` as a keyframe, `change` applied to it. The crop is kept once it is keyed. */
export function motionKeyOps(
  timeline: Timeline,
  clipId: string,
  time: number,
  change: Partial<Pose> = {}
): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    const existing = keyAt(clip.keyframes ?? [], time);
    const pose = poseAt(clip, time);
    const held: readonly Motion[] = cropKeyed(clip) ? MOTIONS : PLACES;
    const key: TransformKeyframe = {
      ...existing,
      time,
      transform: {
        ...existing?.transform,
        ...Object.fromEntries(held.map((m) => [m, pose[m]])),
        ...change,
      },
      ease: existing?.ease ?? 'easeInOut',
    };
    return { keyframes: placed(clip.keyframes ?? [], time, key) };
  });
}

/** Take the position key at `time` off; a mask key at the same time stays. */
export function removeMotionKeyOps(timeline: Timeline, clipId: string, time: number): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => {
    const mask = keyAt(clip.keyframes ?? [], time)?.mask;
    const kept = mask
      ? { time, transform: {}, mask, ease: keyAt(clip.keyframes!, time)!.ease }
      : undefined;
    const keys = placed(clip.keyframes ?? [], time, kept);
    return { keyframes: keys.length ? keys : undefined };
  });
}

export function keyEaseOps(
  timeline: Timeline,
  clipId: string,
  time: number,
  ease: TransformKeyframe['ease']
): TimelineOp[] {
  return lookOps(timeline, clipId, (clip) => ({
    keyframes: clip.keyframes?.map((k) => (k.time === time ? { ...k, ease } : k)),
  }));
}

/**
 * Change the clip's transform. A clip that moves by keyframes takes a change of place, size or angle (and of a keyed
 * crop) as a keyframe at `time`, since its keyframes would hide a change to the still transform.
 */
export function transformOps(
  timeline: Timeline,
  clipId: string,
  change: Partial<Transform>,
  time: number
): TimelineOp[] {
  const clip = lookClip(timeline, clipId)?.clip;
  const moving = clip && motionKeys(clip).length > 0;
  const keyed: readonly Motion[] = clip && cropKeyed(clip) ? MOTIONS : PLACES;
  if (moving && keyed.some((m) => m in change)) {
    return motionKeyOps(timeline, clipId, time, change as Partial<Pose>);
  }
  return lookOps(timeline, clipId, (clip) => ({ transform: { ...transformOf(clip), ...change } }));
}

/** The transition into a clip, as the editor picks it. */
export interface TransitionChoice {
  type: TransitionType;
  duration?: number;
  direction?: Transition['direction'];
  color?: string;
  pack?: { id: string; name: string; mode: Transition['packMode'] };
}

export function transitionOps(
  timeline: Timeline,
  clipId: string,
  choice: TransitionChoice | null
): TimelineOp[] {
  return clipOps(timeline, clipId, () => {
    if (!choice) return { transitionIn: undefined };
    const info = BUILTIN_TRANSITIONS.find((t) => t.id === choice.type);
    const { pack } = choice;
    return {
      transitionIn: {
        type: choice.type,
        duration: clamp(choice.duration ?? info?.defaultDuration ?? 0.5, RANGES.transition),
        direction: choice.direction ?? info?.defaultDirection ?? 'left',
        ...(choice.type === 'dip' && choice.color && { color: choice.color }),
        ...(pack && { packId: pack.id, packName: pack.name, packMode: pack.mode }),
      },
    };
  });
}

/** The media clip that ends where `clipId` starts on its track: the other side of the cut into it. */
export function clipBefore(timeline: Timeline, clipId: string): MediaClip | null {
  const found = mediaClip(timeline, clipId);
  if (!found) return null;
  const start = found.clip.timelineIn;
  return (
    found.track.clips.find(
      (c): c is MediaClip =>
        c.kind === 'media' && c.id !== clipId && Math.abs(clipEnd(c) - start) < 1e-3
    ) ?? null
  );
}

export type SplitKind = 'leads' | 'trails';

/**
 * The step for a J cut (the incoming sound `leads` its picture) or an L cut (the outgoing sound `trails` past it) at
 * the cut from `left` to `right`, by `seconds`; 0 puts the sound back on the cut. The engine works out the clip ops.
 */
export const splitJoinStep = (
  left: string,
  right: string,
  kind: SplitKind,
  seconds: number
): ProposedOp => ({
  op: 'splitJoin',
  leftClipId: left,
  rightClipId: right,
  [kind]: clamp(seconds, { ...RANGES.splitJoin, min: 0 }),
});
