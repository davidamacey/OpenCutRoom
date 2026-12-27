// Places every clip, caption and marker of a Final Cut project on one timeline.
//
// The file nests: connected clips sit inside the clip they hang on, and a compound, multicam or synchronized clip holds
// clips of its own. An element's `offset` is on its parent's clock and its `start` is where its own clock begins. What
// an element contains is limited to the element's length; what is connected to it is not.
// Apple's pages: Story Elements, Timing Attributes, spine, clip, asset-clip, ref-clip, mc-clip, sync-clip, audition.
//
// LTX-Desktop's timeline import (Apache-2.0) showed the idea; none of its code is here (NOTICE).
import {
  newId,
  RenderColor,
  type CaptionClip,
  type ColorClip,
  type Marker,
  type MediaAsset,
  type MediaClip,
  type Transition,
} from '@scarlet/timeline';
import {
  contentClock,
  contentPieces,
  onTimeline,
  overlap,
  type Clock,
  type Span,
} from './clock.js';
import { footageClips } from './footage.js';
import { noteEffects, pictureLook, soundLook, soundOff, type Look, type Size } from './look.js';
import { child, children, FcpxmlError, isOff, timeOf, type LeftOut } from './xml.js';

// prettier-ignore
const STORY = [
  'asset-clip', 'clip', 'video', 'audio', 'title', 'ref-clip', 'mc-clip', 'sync-clip',
  'audition', 'gap', 'spine', 'caption',
];

/** Compound clips inside compound clips multiply, so a small file could ask for millions. */
const MAX_ELEMENTS = 50_000;
const MAX_DEPTH = 40;

/** A clip and where the file stacks it. */
export interface Placed {
  clip: MediaClip | ColorClip | CaptionClip;
  kind: 'video' | 'audio' | 'caption';
  /** Its lanes, from the outermost storyline in. */
  lanes: number[];
  /** A caption's language. */
  role?: string;
  name: string;
  /** The transition into it, as the file names it. */
  transition?: string;
  /** The clip that holds it, whose picture and sound can be written apart. */
  holder?: Element;
  /** Only its picture was asked for here; its sound may come as an element of its own. */
  pictureOnly?: boolean;
}

export interface Context {
  resources: Map<string, Element>;
  media: (asset: Element) => MediaAsset | undefined;
  frame: Size;
  /** The file's own frame rate, which rate conforming works from, and the timeline's. */
  sequenceFps: number;
  fps: number;
  left: LeftOut;
  missing: Set<string>;
}

interface Scope {
  clock: Clock;
  /** What the holder shows and what it lets be heard; a split edit makes them differ. */
  shown: Span;
  heard: Span;
  picture: boolean;
  sound: boolean;
  /** Whether clips connected inside a synchronized clip are heard. */
  connectedSound?: boolean;
  enabled: boolean;
  looks: Look[];
  lanes: number[];
  holder?: Element;
  /** Inside a compound or multicam clip, whose own markers are not the project's. */
  nested: boolean;
  depth: number;
}

const FOREVER: Span = [-Infinity, Infinity];
const last = (value: string) => value.slice(value.lastIndexOf('/') + 1);

/** The file an asset names: `media-rep` from FCPXML 1.9 on, before that the asset itself (page: media-rep). */
export function assetUrl(asset: Element): string {
  const reps = children(asset, 'media-rep');
  const original = reps.find((r) => r.getAttribute('kind') !== 'proxy-media') ?? reps[0];
  return original?.getAttribute('src') ?? asset.getAttribute('src') ?? '';
}

export function decoded(text: string): string {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

export class Walk {
  readonly placed: Placed[] = [];
  readonly markers: Marker[] = [];
  private count = 0;

  constructor(private readonly context: Context) {}

  /** The project's own sequence, whose first frame is the timeline's. */
  sequence(sequence: Element) {
    const zero = timeOf(sequence, 'tcStart') ?? 0;
    this.inside(sequence, {
      clock: { at: -zero, rate: 1 },
      shown: FOREVER,
      heard: FOREVER,
      picture: true,
      sound: true,
      enabled: true,
      looks: [],
      lanes: [],
      nested: false,
      depth: 0,
    });
  }

  private inside(sequence: Element, scope: Scope): Placed[] {
    const spine = child(sequence, 'spine');
    return spine ? this.storyline(spine, scope, timeOf(sequence, 'tcStart') ?? 0) : [];
  }

  /** Elements one after another, with the transitions between them (page: transition). */
  private storyline(spine: Element, scope: Scope, zero = 0): Placed[] {
    const items: { start: number; end: number; clips: Placed[] }[] = [];
    const transitions: { el: Element; start: number; end: number }[] = [];
    let cursor: number | undefined;
    let shift = 0;
    for (const el of children(spine, 'transition', ...STORY)) {
      const active = el.tagName === 'audition' ? children(el, ...STORY)[0] : el;
      const offset = timeOf(el, 'offset');
      if (cursor === undefined) {
        // Some programs count a storyline from zero although its timecode starts later.
        shift = zero > 0 && (offset ?? 0) < zero ? zero : 0;
        cursor = shift;
      }
      const at = offset === undefined ? cursor : offset + shift;
      const length = active ? this.lengthOf(active) : 0;
      const span = this.span(scope.clock, at, length);
      if (el.tagName === 'transition') {
        transitions.push({ el, start: span[0], end: span[1] });
        continue;
      }
      items.push({ start: span[0], end: span[1], clips: this.place(el, scope, at) });
      cursor = at + length;
    }
    for (const transition of transitions) this.join(items, transition);
    return items.flatMap((item) => item.clips);
  }

  /** A transition belongs to the clip it leads into; at the edge of a gap it is a fade. */
  private join(
    items: { start: number; end: number; clips: Placed[] }[],
    { el, start, end }: { el: Element; start: number; end: number }
  ) {
    const hair = 1 / this.context.fps;
    const inTransition = (time: number) => time > start - hair && time < end + hair;
    const next = items.find((item) => inTransition(item.start));
    const before = items.find((item) => inTransition(item.end) && item !== next);
    const pictures = (item?: { clips: Placed[] }) =>
      (item?.clips ?? []).flatMap((p) =>
        p.kind === 'video' && p.clip.kind === 'media' ? [{ placed: p, clip: p.clip }] : []
      );
    const to = pictures(next).find(({ clip }) => Math.abs(clip.timelineIn - next!.start) < hair);
    const from = pictures(before).at(-1);
    const filter = child(el, 'filter-video');
    if (!filter && child(el, 'filter-audio')) return;
    if (to && from) {
      const name = el.getAttribute('name') ?? filter?.getAttribute('name') ?? '';
      const kind = transitionKind(filter?.getAttribute('name') ?? name);
      if (!kind) this.context.left.add('Transitions shown as a dissolve', name);
      const length = Math.min(10, Math.max(0.05, Number((end - start).toFixed(6))));
      to.clip.transitionIn = { type: kind ?? 'dissolve', duration: length, direction: 'left' };
      to.placed.transition = name;
    } else if (to) {
      to.clip.videoFadeIn = Math.max(0, end - to.clip.timelineIn);
    } else if (from && before) {
      from.clip.videoFadeOut = Math.max(0, before.end - start);
    }
  }

  private lengthOf(el: Element): number {
    const own = timeOf(el, 'duration');
    if (own !== undefined) return own;
    const asset = this.context.resources.get(el.getAttribute('ref') ?? '');
    return (asset && timeOf(asset, 'duration')) ?? 0;
  }

  private span(clock: Clock, at: number, length: number): Span {
    const [a, b] = [onTimeline(clock, at), onTimeline(clock, at + length)];
    return a <= b ? [a, b] : [b, a];
  }

  /** One element at `at` on its parent's clock, with all it holds and all connected to it. Returns what it holds. */
  private place(el: Element, scope: Scope, at: number): Placed[] {
    if (++this.count > MAX_ELEMENTS || scope.depth > MAX_DEPTH) {
      throw new FcpxmlError('This project is too large or too deeply nested to import.');
    }
    if (el.tagName === 'audition') {
      // The first is the one in use (page: audition).
      const [active] = children(el, ...STORY);
      return active ? this.place(active, scope, at) : [];
    }
    if (el.tagName === 'spine') {
      const clock = { at: onTimeline(scope.clock, at), rate: scope.clock.rate };
      return this.storyline(el, { ...scope, clock, depth: scope.depth + 1 });
    }

    const { resources, left } = this.context;
    const resource = resources.get(el.getAttribute('ref') ?? '');
    const sequence = resource && (child(resource, 'sequence') ?? child(resource, 'multicam'));
    const start =
      timeOf(el, 'start') ??
      (resource && timeOf(resource, 'start')) ??
      (sequence && timeOf(sequence, 'tcStart')) ??
      0;
    const length = this.lengthOf(el);
    const { rate } = scope.clock;
    const own: Clock = { at: onTimeline(scope.clock, at) - start * rate, rate };
    const soundStart = timeOf(el, 'audioStart') ?? start;
    const soundEnd = soundStart + (timeOf(el, 'audioDuration') ?? start + length - soundStart);
    const source = el.getAttribute('srcEnable');
    const inner: Scope = {
      clock: own,
      shown: overlap(this.span(own, start, length), scope.shown),
      heard: overlap(this.span(own, soundStart, soundEnd - soundStart), scope.heard),
      picture: scope.picture && source !== 'audio' && el.tagName !== 'audio',
      sound: scope.sound && source !== 'video' && el.tagName !== 'video' && !soundOff(el),
      enabled: scope.enabled && !isOff(el),
      looks: [{ el, toTimeline: (time) => onTimeline(own, time) }, ...scope.looks],
      lanes: [...scope.lanes, 0],
      holder: el,
      nested: scope.nested,
      depth: scope.depth + 1,
    };
    noteEffects(el, left);
    if (!scope.nested) this.readMarkers(el, own, inner.shown);

    const held = this.contents(el, resource, sequence, scope, inner, start, length);
    for (const connected of children(el, ...STORY)) {
      const lane = Number(connected.getAttribute('lane') ?? 0);
      if (!lane) continue;
      this.place(
        connected,
        {
          ...scope,
          clock: own,
          sound: scope.connectedSound ?? scope.sound,
          lanes: [...scope.lanes, lane],
          depth: scope.depth + 1,
        },
        timeOf(connected, 'offset') ?? start
      );
    }
    return held;
  }

  private contents(
    el: Element,
    resource: Element | undefined,
    sequence: Element | undefined,
    scope: Scope,
    inner: Scope,
    start: number,
    length: number
  ): Placed[] {
    const { left, sequenceFps } = this.context;
    if (el.tagName === 'gap') return [];
    if (el.tagName === 'title') {
      left.add('Titles', el.getAttribute('name') ?? 'an unnamed title');
      return [];
    }
    if (el.tagName === 'caption') return this.caption(el, scope, inner);
    if (resource?.tagName === 'effect') {
      left.add('Generators', el.getAttribute('name') ?? resource.getAttribute('name') ?? '');
      return [];
    }
    if (resource?.tagName === 'asset') return this.footage(el, resource, scope, inner);

    const pieces = contentPieces(el, sequenceFps);
    if (pieces.length > 1) left.add('Speed changes inside a compound clip (its average is used)');
    const holding = { ...inner, clock: contentClock(inner.clock, pieces, start, length) };
    if (el.tagName === 'ref-clip' && sequence) {
      return this.inside(sequence, { ...holding, nested: true });
    }
    if (el.tagName === 'mc-clip' && sequence) return this.angles(el, sequence, holding);
    if (el.tagName !== 'clip' && el.tagName !== 'sync-clip') {
      left.add('Clips whose media the file does not describe', el.getAttribute('name') ?? '');
      return [];
    }
    const off = (id: string) =>
      children(el, 'sync-source').some((s) => s.getAttribute('sourceID') === id && soundOff(s));
    if (off('connected')) holding.connectedSound = false;
    else if (off('storyline')) holding.connectedSound = holding.sound;
    if (off('storyline')) holding.sound = false;
    return children(el, ...STORY)
      .filter((item) => !Number(item.getAttribute('lane') ?? 0))
      .flatMap((item) => this.place(item, holding, timeOf(item, 'offset') ?? 0));
  }

  /** The angles a multicam clip shows and plays, each cut to the clip (page: Multicam Media). */
  private angles(el: Element, multicam: Element, scope: Scope): Placed[] {
    const all = children(multicam, 'mc-angle');
    const sources = children(el, 'mc-source');
    const zero = timeOf(multicam, 'tcStart') ?? 0;
    const play = (angle: Element | undefined, source?: Element) => {
      const use = source?.getAttribute('srcEnable') ?? 'all';
      if (!angle || use === 'none') return [];
      if (source) noteEffects(source, this.context.left);
      const looks = source
        ? [{ el: source, toTimeline: scope.looks[0]!.toTimeline }, ...scope.looks]
        : scope.looks;
      const picture = scope.picture && use !== 'audio';
      const sound = scope.sound && use !== 'video' && !(source && soundOff(source));
      return this.storyline(angle, { ...scope, looks, picture, sound, nested: true }, zero);
    };
    if (!sources.length) return play(all[0]);
    return sources.flatMap((source) =>
      play(
        all.find((a) => a.getAttribute('angleID') === source.getAttribute('angleID')),
        source
      )
    );
  }

  private footage(el: Element, asset: Element, scope: Scope, inner: Scope): Placed[] {
    const { fps, frame, left, missing, sequenceFps } = this.context;
    const media = this.context.media(asset);
    const name = el.getAttribute('name') ?? asset.getAttribute('name') ?? '';
    const lanes = scope.lanes;
    if (!media) {
      // The handoff writes a solid colour as a still of it.
      const color = RenderColor.safeParse(/^Solid (\S+)$/.exec(name)?.[1]);
      if (color.success) return this.solid(color.data, inner, lanes, name);
      missing.add(decoded(last(assetUrl(asset))) || asset.getAttribute('name') || 'unnamed');
      return [];
    }
    const still = media.kind === 'image' || (media.kind === 'graphic' && !media.duration);
    const hasSound = !still && (media.kind === 'audio' || media.hasAudio !== false);
    const picture = inner.picture && media.kind !== 'audio';
    const sound = inner.sound && hasSound;
    const playing = {
      mediaId: media.id,
      duration: media.duration,
      still,
      origin: timeOf(asset, 'start') ?? 0,
      own: inner.clock,
      pieces: contentPieces(el, sequenceFps),
      fps,
    };
    const make = (kind: 'video' | 'audio', span: Span, heard: boolean): Placed[] => {
      const { clips, short } = footageClips(playing, span);
      if (short) left.add('Parts of clips that run past their footage', name);
      return clips.map((clip) => {
        const from = clip.timelineIn;
        const length = span[1] - span[0];
        if (kind === 'video')
          Object.assign(clip, pictureLook(inner.looks, frame, media, from, left));
        if (heard) Object.assign(clip, soundLook(inner.looks, from, length, left));
        else if (hasSound) clip.volume = 0;
        clip.enabled = inner.enabled;
        const pictureOnly = el.tagName === 'video';
        const placed: Placed = { clip, kind, lanes, name, holder: scope.holder, pictureOnly };
        this.placed.push(placed);
        return placed;
      });
    };
    const near = (a: number, b: number) => Math.abs(a - b) < 0.5 / fps;
    const together = near(inner.shown[0], inner.heard[0]) && near(inner.shown[1], inner.heard[1]);
    if (!picture) return sound ? make('audio', inner.heard, true) : [];
    if (!sound || together) return make('video', inner.shown, sound);
    // A split edit: the sound starts or ends apart from its picture.
    const parts = [...make('video', inner.shown, false), ...make('audio', inner.heard, true)];
    const link = newId('link');
    for (const { clip } of parts) clip.link = link;
    return parts;
  }

  private solid(color: string, inner: Scope, lanes: number[], name: string): Placed[] {
    const { fps, frame, left } = this.context;
    const [timelineIn, timelineOut] = inner.shown.map((t) => Math.round(t * fps) / fps);
    if (!(timelineOut! > timelineIn!) || !inner.picture) return [];
    const look = pictureLook(inner.looks, frame, frame, timelineIn!, left);
    const clip: ColorClip = {
      id: newId('clip'),
      kind: 'color',
      color,
      timelineIn: timelineIn!,
      timelineOut: timelineOut!,
      enabled: inner.enabled,
      opacity: look.opacity ?? 1,
      ...(look.transform && { transform: look.transform }),
      ...(look.opacityKeyframes && { opacityKeyframes: look.opacityKeyframes }),
      ...(look.blendMode && { blendMode: look.blendMode }),
    };
    const placed: Placed = { clip, kind: 'video', lanes, name };
    this.placed.push(placed);
    return [placed];
  }

  private caption(el: Element, scope: Scope, inner: Scope): Placed[] {
    const { fps } = this.context;
    const text = children(el, 'text')
      .map((block) => (block.textContent ?? '').trim())
      .filter(Boolean)
      .join('\n');
    const [timelineIn, timelineOut] = inner.shown.map((t) => Math.round(t * fps) / fps);
    if (!text || !(timelineOut! > timelineIn!)) return [];
    const clip: CaptionClip = {
      id: newId('clip'),
      kind: 'caption',
      text,
      timelineIn: timelineIn!,
      timelineOut: timelineOut!,
      enabled: inner.enabled,
    };
    const role = el.getAttribute('role') ?? '';
    this.placed.push({ clip, kind: 'caption', lanes: scope.lanes, role, name: text });
    return [];
  }

  private readMarkers(el: Element, own: Clock, shown: Span) {
    const hair = 0.5 / this.context.fps;
    for (const mark of children(el, 'marker', 'chapter-marker')) {
      const at = timeOf(mark, 'start');
      if (at === undefined) continue;
      const time = Math.max(0, onTimeline(own, at));
      if (time < shown[0] - hair || time > shown[1] - hair) continue;
      const end = time + (timeOf(mark, 'duration') ?? 0) * own.rate;
      const done = mark.getAttribute('completed');
      const chapter = mark.tagName === 'chapter-marker';
      this.markers.push({
        id: newId('mrk'),
        time,
        // Final Cut gives every marker a length; one frame is a point.
        ...(end - time > 1.5 / this.context.fps && { end }),
        kind: chapter ? 'chapter' : done === null ? 'note' : 'todo',
        text: mark.getAttribute('value') ?? '',
        resolved: done === '1',
      });
    }
  }
}

/** Final Cut's own transitions that this editor has. */
function transitionKind(name: string): Transition['type'] | undefined {
  const known: [RegExp, Transition['type']][] = [
    [/dissolve/i, 'dissolve'],
    [/fade to colou?r/i, 'dip'],
    [/push/i, 'push'],
    [/slide/i, 'slide'],
    [/wipe/i, 'wipe'],
  ];
  return known.find(([pattern]) => pattern.test(name))?.[1];
}
