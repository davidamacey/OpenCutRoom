// A clip's picture and sound adjustments: frame, crop, opacity and level, with their keyframes.
// Apple's pages: adjust-transform, adjust-crop, adjust-conform, adjust-blend, adjust-volume, keyframeAnimation.
import type { MediaClip, Transform, TransformKeyframe } from '@scarlet/timeline';
import { child, children, isOff, numbers, timeOf, type LeftOut } from './xml.js';

/** An element whose adjustments a clip takes, and where its own clock falls on the timeline. */
export interface Look {
  el: Element;
  toTimeline: (time: number) => number;
}

export interface Size {
  width: number;
  height: number;
}

type Ease = TransformKeyframe['ease'];
interface Key {
  time: number;
  value: number;
  ease: Ease;
}

const EASES: Record<string, Ease> = { easeIn: 'easeIn', easeOut: 'easeOut', ease: 'easeInOut' };
const round = (n: number, places = 6): number => Number(n.toFixed(places));

/** One dimension of a keyed parameter, timed from the clip's start. X and Y can be keyed together or apart. */
function keysOf(look: Look, param: Element | undefined, dimension: number, from: number): Key[] {
  if (!param) return [];
  const own = child(param, 'keyframeAnimation');
  const nested = children(param, 'param').find(
    (p) => p.getAttribute('name') === ['X', 'Y'][dimension]
  );
  const animation = own ?? (nested && child(nested, 'keyframeAnimation'));
  if (!animation) return [];
  const keys = children(animation, 'keyframe').flatMap((key) => {
    const time = timeOf(key, 'time');
    const values = numbers(key.getAttribute('value'));
    const value = values[own ? dimension : 0] ?? values[0];
    if (time === undefined || value === undefined) return [];
    const ease = EASES[key.getAttribute('interp') ?? ''] ?? 'linear';
    return [{ time: round(look.toTimeline(time) - from), value, ease }];
  });
  return keys.sort((a, b) => a.time - b.time);
}

const paramOf = (el: Element, name: string) =>
  children(el, 'param').find((p) => (p.getAttribute('name') ?? '').toLowerCase() === name);

/** A keyed value at a moment, in a straight line between keys. */
function valueAt(keys: Key[], time: number, still: number): number {
  const next = keys.findIndex((key) => key.time >= time);
  if (!keys.length) return still;
  if (next <= 0) return (next === 0 ? keys[0] : keys.at(-1))!.value;
  const a = keys[next - 1]!;
  const b = keys[next]!;
  return a.value + ((b.value - a.value) * (time - a.time)) / (b.time - a.time);
}

const PLAIN: Transform = {
  x: 0,
  y: 0,
  scale: 1,
  rotation: 0,
  cropLeft: 0,
  cropRight: 0,
  cropTop: 0,
  cropBottom: 0,
};

/** The nearest element that makes an adjustment: the clip itself, then what holds it. */
function find(looks: Look[], tag: string): { look: Look; el: Element } | undefined {
  for (const look of looks) {
    const el = child(look.el, tag);
    if (el && !isOff(el)) return { look, el };
  }
  return undefined;
}

/** How much larger than "fit" the picture is drawn. */
function conformScale(looks: Look[], frame: Size, media: Partial<Size>): number {
  const type = find(looks, 'adjust-conform')?.el.getAttribute('type');
  if (!media.width || !media.height || !type || type === 'fit') return 1;
  const across = frame.width / media.width;
  const down = frame.height / media.height;
  const fit = Math.min(across, down);
  return (type === 'fill' ? Math.max(across, down) : 1) / fit;
}

function cropOf(looks: Look[], media: Partial<Size>, left: LeftOut): Partial<Transform> {
  const crop = find(looks, 'adjust-crop')?.el;
  if (!crop) return {};
  const mode = crop.getAttribute('mode');
  const rect = child(crop, mode === 'trim' ? 'trim-rect' : 'crop-rect');
  if (mode === 'pan') left.add('Ken Burns moves');
  if (!rect || mode === 'pan') return {};
  // Every side is a percentage of the footage's height.
  const across = media.width && media.height ? media.height / media.width : 1;
  const side = (name: string, scale: number) => {
    const value = (numbers(rect.getAttribute(name))[0] ?? 0) / 100;
    return round(Math.min(1, Math.max(0, value * scale)));
  };
  return {
    cropLeft: side('left', across),
    cropRight: side('right', across),
    cropTop: side('top', 1),
    cropBottom: side('bottom', 1),
  };
}

function frameOf(looks: Look[], frame: Size, media: Partial<Size>, from: number, left: LeftOut) {
  const conform = conformScale(looks, frame, media);
  const base: Transform = { ...PLAIN, ...cropOf(looks, media, left), scale: round(conform) };
  const found = find(looks, 'adjust-transform');
  if (!found) return { base, keyframes: [] };
  const { el, look } = found;
  const [px = 0, py = 0] = numbers(el.getAttribute('position'));
  const [sx = 1, sy = sx] = numbers(el.getAttribute('scale'));
  const [turn = 0] = numbers(el.getAttribute('rotation'));
  if (numbers(el.getAttribute('anchor')).some((n) => n !== 0)) left.add('Moved anchor points');
  if (Math.abs(Math.abs(sx) - Math.abs(sy)) > 1e-3) left.add('Uneven scaling (width is used)');
  // Position is a percentage of the frame's height, up and to the right; rotation turns anticlockwise.
  const x = (value: number) => round((value * frame.height) / frame.width / 100);
  const y = (value: number) => round(-value / 100);
  const scale = (value: number) => round(Math.max(1e-4, Math.abs(value) * conform));
  Object.assign(base, { x: x(px), y: y(py), scale: scale(sx), rotation: round(-turn) });
  if (sx < 0) base.flipX = true;
  if (sy < 0) base.flipY = true;

  const keys = (name: string, dimension = 0) => keysOf(look, paramOf(el, name), dimension, from);
  const moves = {
    x: keys('position'),
    y: keys('position', 1),
    s: keys('scale'),
    r: keys('rotation'),
  };
  const moments = new Map<number, Ease>();
  for (const list of Object.values(moves)) {
    for (const key of list) {
      if (!moments.has(key.time) || key.ease !== 'linear') moments.set(key.time, key.ease);
    }
  }
  const keyframes = [...moments]
    .sort(([a], [b]) => a - b)
    .map(([time, ease]): TransformKeyframe => {
      const transform: TransformKeyframe['transform'] = {};
      if (moves.x.length || moves.y.length) {
        transform.x = x(valueAt(moves.x, time, px));
        transform.y = y(valueAt(moves.y, time, py));
      }
      if (moves.s.length) transform.scale = scale(valueAt(moves.s, time, sx));
      if (moves.r.length) transform.rotation = round(-valueAt(moves.r, time, turn));
      return { time, ease, transform };
    });
  return { base, keyframes };
}

/** Final Cut's blend modes that this editor has (page: adjust-blend, Blend Modes). */
const BLENDS: Record<number, MediaClip['blendMode']> = {
  0: 'normal',
  4: 'multiply',
  8: 'add',
  10: 'screen',
  12: 'add',
  14: 'overlay',
};

/** The picture's settings, for a clip that starts at `from` on the timeline. */
export function pictureLook(
  looks: Look[],
  frame: Size,
  media: Partial<Size>,
  from: number,
  left: LeftOut
): Partial<MediaClip> {
  const { base, keyframes } = frameOf(looks, frame, media, from, left);
  const out: Partial<MediaClip> = {};
  if (Object.entries(base).some(([name, value]) => PLAIN[name as keyof Transform] !== value)) {
    out.transform = base;
  }
  if (keyframes.length) out.keyframes = keyframes;
  const blend = find(looks, 'adjust-blend');
  if (!blend) return out;
  const unit = (n: number) => Math.min(1, Math.max(0, n));
  const keys = keysOf(blend.look, paramOf(blend.el, 'amount'), 0, from);
  if (keys.length) {
    out.opacityKeyframes = keys.map(({ time, value, ease }) => ({
      time,
      opacity: unit(value),
      ease,
    }));
  } else {
    out.opacity = unit(numbers(blend.el.getAttribute('amount'))[0] ?? 1);
  }
  const [mode] = numbers(blend.el.getAttribute('mode'));
  if (mode === undefined) return out;
  if (BLENDS[mode]) out.blendMode = BLENDS[mode];
  else left.add('Blend modes other than multiply, add, screen and overlay');
  return out;
}

/** Final Cut's silence, and the most the engine raises a clip. */
const SILENT_DB = -96;
const MAX_DB = 24;
const clampDb = (db: number) => Math.min(MAX_DB, Math.max(SILENT_DB, db));

/** Whether every sound component of a clip is switched off (page: audio-channel-source). */
export function soundOff(el: Element): boolean {
  const sources = children(el, 'audio-channel-source', 'audio-role-source');
  return sources.length > 0 && sources.every((s) => isOff(s) || s.getAttribute('active') === '0');
}

/** The level an element sets: on itself, or on the one sound component it has in use. */
function volumeOf(el: Element, left: LeftOut): Element | undefined {
  const own = child(el, 'adjust-volume');
  const sources = children(el, 'audio-channel-source', 'audio-role-source').filter(
    (s) => !isOff(s) && s.getAttribute('active') !== '0'
  );
  if (sources.some((s) => child(s, 'mute'))) left.add('Muted stretches of a clip');
  const parts = sources.flatMap((s) => children(s, 'adjust-volume'));
  if (sources.length > 1 && parts.length) {
    left.add('Separate levels for a clip’s sound channels');
    return own;
  }
  return own ?? parts[0];
}

/** The sound's settings, for a clip that starts at `from` and lasts `length`. Levels of a clip and its holder add up. */
export function soundLook(
  looks: Look[],
  from: number,
  length: number,
  left: LeftOut
): Partial<MediaClip> {
  const out: Partial<MediaClip> = {};
  let level = 0;
  for (const look of looks) {
    const el = volumeOf(look.el, left);
    if (!el) continue;
    const amount = paramOf(el, 'amount');
    const keys = out.volumeKeyframes ? [] : keysOf(look, amount, 0, from);
    if (keys.length) {
      out.volumeKeyframes = keys.map(({ time, value, ease }) => ({
        time,
        db: clampDb(value),
        ease,
      }));
    } else {
      level += numbers(el.getAttribute('amount'))[0] ?? 0;
    }
    const fade = (tag: string) => {
      const found = amount && child(amount, tag);
      return Math.min(length, Math.max(0, (found && timeOf(found, 'duration')) ?? 0));
    };
    out.audioFadeIn ||= round(fade('fadeIn'));
    out.audioFadeOut ||= round(Math.min(length - out.audioFadeIn, fade('fadeOut')));
  }
  out.volume = level <= SILENT_DB ? 0 : round(10 ** (clampDb(level) / 20));
  return out;
}

/** Notes the effects and adjustments nothing here reads. */
export function noteEffects(el: Element, left: LeftOut) {
  const READ = ['crop', 'transform', 'conform', 'blend', 'volume', 'colorConform'];
  for (const part of el.children) {
    if (isOff(part)) continue;
    if (part.tagName === 'filter-video' || part.tagName === 'filter-audio') {
      left.add('Effects', part.getAttribute('name') ?? 'an unnamed effect');
    } else if (part.tagName === 'filter-video-mask') {
      left.add('Effects', 'a masked effect');
    } else if (part.tagName.startsWith('adjust-')) {
      const name = part.tagName.slice('adjust-'.length);
      if (!READ.includes(name)) {
        left.add('Adjustments', name.replace(/([A-Z])/g, ' $1').toLowerCase());
      }
    }
  }
}
