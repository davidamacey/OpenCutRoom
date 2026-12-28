// Compound clips: several clips as one, whose `mediaId` names a small timeline kept in the video's own (`compounds`).
// What each command sends; the engine's own ops do the work.
import {
  clipEnd,
  compoundTimeline,
  findClipLocation,
  findCompound,
  isCompoundClip,
  isCompoundId,
  newId,
  setOnCompound,
  sourceAt,
  sourceToTimeline,
  timelineDuration,
  tracksHeld,
  withoutCompounds,
  type Clip,
  type Compound,
  type MediaAsset,
  type MediaClip,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';

/** What `editCompound` runs inside a definition. */
type InsideOps = Extract<TimelineOp, { op: 'editCompound' }>['ops'];

export const NOT_INSIDE = 'Go back to the whole video for this.';

const TOOLS = 'AI masks, takes, smooth slow motion and the sound tools';

/** Why the tools that send a clip's recording away can't take this one: they know clips of the whole video by id. */
export function needsRecording(clip: Clip, inside: boolean): string | null {
  if (inside) return `${TOOLS} work on clips of the whole video, not inside a compound clip.`;
  return isCompoundClip(clip)
    ? `${TOOLS} work on one recording. Take the compound clip apart to use them.`
    : null;
}

/** The compound clip `clipId`, its definition and its track; null when it is another clip. */
export function compoundOn(
  timeline: Timeline | null,
  clipId: string | undefined
): { clip: MediaClip; compound: Compound; track: Track } | null {
  const at = timeline && clipId ? findClipLocation(timeline, clipId) : undefined;
  if (!timeline || !at || !isCompoundClip(at.clip)) return null;
  const compound = findCompound(timeline, at.clip.mediaId);
  return compound ? { clip: at.clip, compound, track: at.track } : null;
}

/** How many clips of the video play the definition `id`, inside other compound clips too. */
export const compoundUses = (timeline: Timeline, id: string): number =>
  mediaClips(tracksHeld(timeline)).filter((clip) => clip.mediaId === id).length;

/** The timeline inside the definition `id`, or the video itself without one. Null when it is no longer there. */
export function openedIn(timeline: Timeline | null, id: string | undefined): Timeline | null {
  if (!timeline || !id) return timeline;
  return compoundTimeline(timeline, id) ?? null;
}

/** Sets something only the whole video has, its caption style or loudness; a compound clip has a name. */
export const setsWholeVideo = (op: TimelineOp): boolean =>
  op.op === 'setTimeline' && Object.keys(op.patch).some((key) => key !== 'name');

/** Ops made on the inside of `id`, as the video takes them. */
export const wrapped = (ops: TimelineOp[], id: string | undefined): TimelineOp[] =>
  id && ops.length ? [{ op: 'editCompound', compoundId: id, ops: ops as InsideOps }] : ops;

/** The second inside `clip` that plays at `playhead`, kept on what it shows. */
export const insideTime = (clip: MediaClip, playhead: number): number =>
  Math.min(clip.sourceOut, Math.max(clip.sourceIn, sourceAt(clip, playhead)));

/** The moment of `timeline` at which its clip `clipId` plays its second `time`, or the end of the clip nearest it. */
export function outsideTime(timeline: Timeline, clipId: string, time: number): number | null {
  const at = compoundOn(timeline, clipId);
  if (!at) return null;
  const plays = sourceToTimeline(at.clip, time);
  return Math.min(clipEnd(at.clip), Math.max(at.clip.timelineIn, plays));
}

/** A name no other compound clip of the video has: “Compound clip”, then “Compound clip 2”. */
export function newName(timeline: Timeline): string {
  const taken = new Set(timeline.compounds?.map((c) => c.name));
  const name = 'Compound clip';
  for (let n = 1; ; n++) {
    const next = n === 1 ? name : `${name} ${n}`;
    if (!taken.has(next)) return next;
  }
}

/** Ids are given here, so the clip can be selected before the save answers and every replay makes the same one. */
export function makeOps(
  timeline: Timeline,
  clipIds: readonly string[]
): { ops: TimelineOp[]; clipId: string } {
  const clipId = newId('clip');
  const op: TimelineOp = {
    op: 'makeCompound',
    clipIds: [...clipIds],
    name: newName(timeline),
    compoundId: newId('compound'),
    clipId,
    trackId: newId('track'),
  };
  return { ops: [op], clipId };
}

/** What taking `clipId` apart loses, as a sentence; null when its parts carry everything. */
export function lostApart(timeline: Timeline, clipId: string): string | null {
  const at = compoundOn(timeline, clipId);
  const set = at ? setOnCompound(at.clip, at.track) : [];
  return set.length
    ? `What was set on the compound clip came off with it: ${set.join(', ')}. Undo brings it back.`
    : null;
}

/**
 * The video with the clips inside its compound clips laid where they play, to read what is said in them, and which clip
 * or track of the video plays one of those. One that runs backwards, is held or changes speed is left out.
 */
export function playedThrough(timeline: Timeline): {
  timeline: Timeline;
  outer: (id: string) => string;
} {
  const played = withoutCompounds(timeline).timeline;
  if (played === timeline) return { timeline, outer: (id) => id };
  const own = new Set(timeline.tracks.flatMap((t) => [t.id, ...t.clips.map((c) => c.id)]));
  // The engine names an inner clip or track after the ones it lies in, the outermost first.
  return { timeline: played, outer: (id) => (own.has(id) ? id : id.slice(0, id.indexOf('/'))) };
}

const mediaClips = (tracks: readonly Track[]) =>
  tracks.flatMap((t) => t.clips.filter((c) => c.kind === 'media'));

/**
 * The compound clips of `timeline` as files the timeline's tools can measure: a name, a length to trim within, and
 * whether there is a picture and sound. Nothing can be read from them.
 */
export function compoundAssets(
  timeline: Timeline | null,
  files: ReadonlyMap<string, MediaAsset>
): MediaAsset[] {
  const found = new Map<string, MediaAsset>();
  const assetOf = (compound: Compound): MediaAsset => {
    const known = found.get(compound.id);
    if (known) return known;
    const heard = mediaClips(compound.tracks).some((clip) => {
      const inner = timeline!.compounds!.find((c) => c.id === clip.mediaId);
      return (inner ? assetOf(inner) : files.get(clip.mediaId))?.hasAudio;
    });
    const asset: MediaAsset = {
      id: compound.id,
      kind: compound.tracks.some((t) => t.kind === 'video') ? 'video' : 'audio',
      name: compound.name,
      path: '',
      duration: timelineDuration({ ...timeline!, tracks: compound.tracks }),
      hasAudio: heard,
    };
    found.set(compound.id, asset);
    return asset;
  };
  return (timeline?.compounds ?? []).map(assetOf);
}

/** The file whose picture is the main one inside the definition `id` at its second `time`: a small picture of it. */
export function pictureInside(
  timeline: Timeline,
  id: string,
  time: number
): { mediaId: string; time: number } | null {
  const compound = findCompound(timeline, id);
  for (const track of compound?.tracks.filter((t) => t.kind === 'video' && !t.hidden) ?? []) {
    const clip = track.clips.find((c) => c.timelineIn <= time && time < clipEnd(c));
    if (clip?.kind !== 'media') continue;
    const at = Math.max(0, sourceAt(clip, time));
    return isCompoundId(clip.mediaId)
      ? pictureInside(timeline, clip.mediaId, at)
      : { mediaId: clip.mediaId, time: at };
  }
  return null;
}
