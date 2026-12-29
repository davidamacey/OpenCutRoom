// The imported clips as tracks, with what Final Cut's file cannot say taken back from the cut it is reviewed against:
// effects, masks, caption styles, eased ramps and the tracks' own settings.
import {
  clipDuration,
  clipEnd,
  newId,
  transitionKindLabel,
  type CaptionClip,
  type Clip,
  type Marker,
  type MediaClip,
  type Timeline,
  type Track,
} from '@scarlet/timeline';
import { withAdjustments } from './adjustments.js';
import type { Placed } from './walk.js';

const NEAR = 1e-3;

/** By lane, outermost first: a lane that is not written is the storyline's own, 0. */
function byLane(a: number[], b: number[]): number {
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const order = (a[i] ?? 0) - (b[i] ?? 0);
    if (order) return order;
  }
  return 0;
}

/**
 * A clip whose picture and sound the file writes as elements of their own is one clip here, and so are the channels
 * of one recording.
 */
export function joinPictureAndSound(placed: Placed[], frame: number): Placed[] {
  const kept: Placed[] = [];
  const held = new Map<Element, { placed: Placed; clip: MediaClip; heard: boolean }[]>();
  for (const pass of ['video', 'audio', 'caption'] as const) {
    for (const item of placed) {
      if (item.kind !== pass) continue;
      const { clip, holder } = item;
      if (!holder || clip.kind !== 'media') {
        kept.push(item);
        continue;
      }
      const beside = held.get(holder) ?? [];
      held.set(holder, beside);
      const twin =
        pass === 'audio' &&
        beside.find(
          (other) =>
            other.clip.mediaId === clip.mediaId &&
            (other.placed.pictureOnly || other.placed.kind === 'audio') &&
            Math.abs(other.clip.timelineIn - clip.timelineIn) < frame / 2 &&
            Math.abs(other.clip.sourceIn - clip.sourceIn) < frame / 2 &&
            Math.abs(clipDuration(other.clip) - clipDuration(clip)) < frame / 2
        );
      if (!twin) {
        beside.push({ placed: item, clip, heard: pass === 'audio' });
        kept.push(item);
      } else if (!twin.heard) {
        const { volume, volumeKeyframes, audioFadeIn, audioFadeOut } = clip;
        Object.assign(twin.clip, { volume, audioFadeIn, audioFadeOut });
        if (volumeKeyframes) twin.clip.volumeKeyframes = volumeKeyframes;
        twin.heard = true;
      }
    }
  }
  return kept;
}

/** The clip of the current cut that plays the same part of the same footage, if any. */
function matcher(base: Timeline) {
  const byMedia = new Map<string, MediaClip[]>();
  const captions = new Map<string, CaptionClip[]>();
  const trackOf = new Map<string, Track>();
  for (const track of base.tracks) {
    for (const clip of track.clips) {
      trackOf.set(clip.id, track);
      if (clip.kind === 'media') {
        byMedia.set(clip.mediaId, [...(byMedia.get(clip.mediaId) ?? []), clip]);
      } else if (clip.kind === 'caption') {
        captions.set(clip.text, [...(captions.get(clip.text) ?? []), clip]);
      }
    }
  }
  const used = new Set<string>();
  const nearest = <C extends Clip>(clips: C[], at: number): C | undefined =>
    clips
      .filter((c) => !used.has(c.id))
      .sort((a, b) => Math.abs(a.timelineIn - at) - Math.abs(b.timelineIn - at))[0];

  function match({ clip, kind }: Placed): Clip | undefined {
    if (clip.kind === 'color') return undefined;
    if (clip.kind === 'caption') {
      return nearest(captions.get(clip.text) ?? [], clip.timelineIn);
    }
    const shared = (c: MediaClip) =>
      Math.min(c.sourceOut, clip.sourceOut) - Math.max(c.sourceIn, clip.sourceIn);
    const takes = (byMedia.get(clip.mediaId) ?? []).filter(
      (c) => !used.has(c.id) && trackOf.get(c.id)?.kind === kind && shared(c) > NEAR
    );
    const most = Math.max(...takes.map(shared));
    return nearest(
      takes.filter((c) => shared(c) > most - NEAR),
      clip.timelineIn
    );
  }
  return {
    trackOf,
    take(placed: Placed) {
      const found = match(placed);
      if (found) used.add(found.id);
      return found;
    },
  };
}

/** What the file cannot carry, from the clip this one was. */
function inherit(clip: MediaClip, was: MediaClip, placed: Placed, frame: number) {
  const shift = (was.sourceIn - clip.sourceIn) / (clip.speed || 1);
  const moved = <K extends { time: number }>(keys: K[]) =>
    keys.map((key) => ({ ...key, time: key.time * (was.speed / clip.speed) + shift }));
  clip.id = was.id;
  clip.effects = was.effects.map((effect) => ({
    ...effect,
    ...(effect.keyframes && {
      keyframes: Object.fromEntries(
        Object.entries(effect.keyframes).map(([param, keys]) => [param, moved(keys)])
      ),
    }),
  }));
  if (was.link) clip.link ??= was.link;
  if (was.audioTrack !== undefined) clip.audioTrack = was.audioTrack;
  if (was.blendMode && !clip.blendMode) clip.blendMode = was.blendMode;
  if (was.subjectMask) clip.subjectMask = was.subjectMask;
  if (was.sphericalCamera) {
    const { keyframes, ...pose } = was.sphericalCamera;
    clip.sphericalCamera = { ...pose, ...(keyframes && { keyframes: moved(keyframes) }) };
  }
  if (was.mask) {
    clip.mask = was.mask;
    const keyed = (was.keyframes ?? []).filter((key) => key.mask);
    if (keyed.length) {
      clip.keyframes = [
        ...(clip.keyframes ?? []),
        ...moved(keyed).map((key) => ({ ...key, transform: {} })),
      ].sort((a, b) => a.time - b.time);
    }
  }
  if (was.transform) {
    const { cornerRadius, flipX, flipY, borderWidth, borderColor, shadow } = was.transform;
    const plain = { x: 0, y: 0, scale: 1, rotation: 0 };
    const crop = { cropLeft: 0, cropRight: 0, cropTop: 0, cropBottom: 0 };
    const extra = { cornerRadius, flipX, flipY, borderWidth, borderColor, shadow };
    const set = Object.fromEntries(Object.entries(extra).filter(([, v]) => v !== undefined));
    if (Object.keys(set).length) clip.transform = { ...plain, ...crop, ...set, ...clip.transform };
  }
  if (clip.transitionIn && was.transitionIn) {
    if (transitionKindLabel(was.transitionIn) === placed.transition) {
      clip.transitionIn = { ...was.transitionIn, duration: clip.transitionIn.duration };
    }
  }
  const sameStart = Math.abs(was.sourceIn - clip.sourceIn) < 2 * frame;
  const length = clipDuration(clip);
  if (was.freezeFrame && sameStart && clip.speed === was.speed && !clip.reverse) {
    // The file plays a held frame as the footage that follows it.
    clip.freezeFrame = true;
    clip.sourceIn = was.sourceIn;
    clip.sourceOut = was.sourceIn + length * clip.speed;
  } else if (
    was.speedKeyframes?.length &&
    clip.speedKeyframes &&
    !!was.reverse === !!clip.reverse &&
    sameStart &&
    Math.abs(clipDuration(was) - length) < frame
  ) {
    // The file writes a ramp as short straight pieces.
    clip.speedKeyframes = was.speedKeyframes;
    clip.sourceIn = was.sourceIn;
    clip.sourceOut = was.sourceOut;
    clip.speed = was.speed;
  }
}

function fitFades(clip: MediaClip) {
  const length = clipDuration(clip);
  clip.videoFadeIn = Math.min(clip.videoFadeIn, length);
  clip.videoFadeOut = Math.min(clip.videoFadeOut, length - clip.videoFadeIn);
  clip.audioFadeIn = Math.min(clip.audioFadeIn, length);
  clip.audioFadeOut = Math.min(clip.audioFadeOut, length - clip.audioFadeIn);
}

const KINDS = ['video', 'audio', 'caption'] as const;
const PREFIX = { video: 'V', audio: 'A', caption: 'Captions ' };

/** Clips by lane, a lane split where the file overlaps its own clips. Pictures go bottom up, sound top down. */
function layers(placed: Placed[], kind: Track['kind']): Placed[][] {
  const lanes: { lanes: number[]; role: string; rows: Placed[][] }[] = [];
  const own = placed.filter((p) => p.kind === kind);
  for (const item of own.sort((a, b) => a.clip.timelineIn - b.clip.timelineIn)) {
    const role = item.role ?? '';
    let lane = lanes.find((l) => l.role === role && !byLane(l.lanes, item.lanes));
    if (!lane) lanes.push((lane = { lanes: item.lanes, role, rows: [] }));
    const free = lane.rows.find((row) => clipEnd(row.at(-1)!.clip) <= item.clip.timelineIn + NEAR);
    if (free) free.push(item);
    else lane.rows.push([item]);
  }
  const up = kind === 'audio' ? -1 : 1;
  return lanes.sort((a, b) => up * byLane(a.lanes, b.lanes)).flatMap((lane) => lane.rows);
}

export interface Names {
  /** The names a clip has only because its file does. */
  ofFile: (mediaId: string, name: string) => boolean;
}

/** The cut the file describes, made from the current one. */
export function mergeInto(
  base: Timeline,
  placed: Placed[],
  markers: Marker[],
  names: Names,
  fps: number
): Timeline {
  const { trackOf, take } = matcher(base);
  const taken = new Set<string>();
  const tracks = KINDS.flatMap((kind) => {
    const made = layers(placed, kind).map((row, i): Track => {
      const votes = new Map<Track, number>();
      const clips = row.map((item) => {
        const { clip, name } = item;
        const was = take(item);
        const track = was && trackOf.get(was.id);
        if (track) votes.set(track, (votes.get(track) ?? 0) + 1);
        if (clip.kind === 'media') {
          if (!names.ofFile(clip.mediaId, name)) clip.label = name;
          if (was?.kind === 'media') inherit(clip, was, item, 1 / fps);
          fitFades(clip);
        } else if (clip.kind === 'caption' && was?.kind === 'caption') {
          const by = clip.timelineIn - was.timelineIn;
          clip.id = was.id;
          if (was.style) clip.style = was.style;
          const same = Math.abs(clipDuration(was) - clipDuration(clip)) < 1.5 / fps;
          if (was.words && same) {
            clip.words = was.words.map((w) => ({ ...w, start: w.start + by, end: w.end + by }));
          }
        }
        return { clip, was };
      });
      const from = [...votes]
        .filter(([track]) => !taken.has(track.id))
        .sort((a, b) => b[1] - a[1])[0]?.[0];
      if (from) taken.add(from.id);
      const track: Track = {
        ...(from ?? { id: newId('trk'), name: `${PREFIX[kind]}${i + 1}` }),
        kind,
        muted: false,
        hidden: false,
        clips: clips.map(({ clip }) => clip),
      };
      // The file writes a switched-off track as switched-off clips.
      const off = from && (from.muted || from.hidden);
      if (off && clips.every(({ clip, was }) => !clip.enabled && was)) {
        Object.assign(track, { muted: from.muted, hidden: from.hidden });
        for (const { clip, was } of clips) clip.enabled = was!.enabled;
      }
      return track;
    });
    const empty = base.tracks.filter((t) => t.kind === kind && !t.clips.length);
    return [...made, ...empty];
  });
  const graded = withAdjustments(base, tracks, fps);
  const old = [...base.markers];
  const kept = markers.map((marker): Marker => {
    const same = old.findIndex((m) => m.text === marker.text);
    if (same < 0) return marker;
    const [was] = old.splice(same, 1);
    const kind = marker.kind === 'note' ? (was!.kind === 'agent' ? 'agent' : 'note') : marker.kind;
    return { ...was!, ...marker, id: was!.id, kind };
  });
  kept.sort((a, b) => a.time - b.time);
  return { ...base, version: 'draft', parent: base.version, tracks: graded, markers: kept };
}
