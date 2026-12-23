// Which clips are one thing to the editor, and the ops that link them. A link is the engine's stored `link`: clips that
// share one are one shot, which the engine's edits keep together (Scarlet links.ts). A picture and sound merely in sync
// are separate clips.
import {
  clipEnd,
  detachedAudioClip,
  findClipLocation,
  linkedPartners,
  newId,
  type MediaAsset,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import { newTrack } from './edits';

/**
 * What a click selects with Linked selection on: `clipId` and the clips that share its stored link, as Final Cut
 * selects a clip with its linked items only. So one unlinked with Ctrl+L is selected alone.
 */
export function linkGroup(clipId: string, timeline: Timeline): string[] {
  const at = findClipLocation(timeline, clipId);
  return at ? [clipId, ...linkedPartners(timeline, at.clip).map((p) => p.clip.id)] : [clipId];
}

/**
 * The clips an edit of `clipId` from the inspector changes with it: those of its link group that are selected too. A
 * click selects the group with Linked selection on, and one side alone with it off or with Alt.
 */
export function selectedGroup(
  clipId: string,
  timeline: Timeline,
  selected: readonly string[]
): string[] {
  return linkGroup(clipId, timeline).filter((id) => id === clipId || selected.includes(id));
}

const relink = (clipId: string, link: string | null): TimelineOp => ({
  op: 'updateClip',
  clipId,
  patch: { link },
});

/** `ops` made with the clips of `apart` (id to link) unlinked, and linked again after. */
export function unlinkedFor(apart: ReadonlyMap<string, string>, ops: TimelineOp[]): TimelineOp[] {
  if (!apart.size) return ops;
  const clips = [...apart];
  return [
    ...clips.map(([id]) => relink(id, null)),
    ...ops,
    ...clips.map(([id, link]) => relink(id, link)),
  ];
}

/** The linked partners an edit of the `selected` clips leaves behind, by id, with their links. */
export function leftBehind(timeline: Timeline, selected: readonly string[]): Map<string, string> {
  const left = new Map<string, string>();
  for (const id of selected) {
    const at = findClipLocation(timeline, id);
    for (const partner of at ? linkedPartners(timeline, at.clip) : []) {
      const { id: other, link } = partner.clip;
      if (link && !selected.includes(other)) left.set(other, link);
    }
  }
  return left;
}

/**
 * Ctrl+L: unlink the selected clips when any has a link, else link them as one shot, which needs clips on two tracks
 * or more. Unlinking takes only the selected clips out, so one side picked alone leaves the rest linked.
 */
export function toggleLinkOps(timeline: Timeline, ids: readonly string[]): TimelineOp[] {
  const placed = ids.flatMap((id) => findClipLocation(timeline, id) ?? []);
  if (placed.some((p) => p.clip.link)) {
    return placed.filter((p) => p.clip.link).map((p) => relink(p.clip.id, null));
  }
  if (new Set(placed.map((p) => p.track.id)).size < 2) return [];
  const link = newId('link');
  return placed.map((p) => relink(p.clip.id, link));
}

/**
 * `ops` made on the `selected` clips only. The engine moves, trims, slips and slides a linked clip with its partners,
 * so a partner left out of the selection (picked alone with Alt, or with linked selection off) is unlinked for the
 * edit and linked again after it: it stays where it is, still linked, as one side moved alone does in an NLE.
 */
export function apartFrom(
  timeline: Timeline,
  selected: readonly string[],
  ops: TimelineOp[]
): TimelineOp[] {
  return ops.length ? unlinkedFor(leftBehind(timeline, selected), ops) : ops;
}

/**
 * Detach a picture's sound: a copy that plays it goes on an audio track free over the clip's time (else a new one),
 * linked to the picture, which goes silent. Nothing for a clip with no sound to give, or one already linked.
 */
export function detachSoundOps(
  timeline: Timeline,
  clipId: string,
  media: ReadonlyMap<string, MediaAsset>
): TimelineOp[] {
  const at = findClipLocation(timeline, clipId);
  if (!at || at.track.kind !== 'video' || at.clip.kind !== 'media') return [];
  const clip = at.clip;
  if (!media.get(clip.mediaId)?.hasAudio || clip.volume <= 0) return [];
  if (linkedPartners(timeline, clip).length) return [];
  const start = clip.timelineIn;
  const end = clipEnd(clip);
  const free = timeline.tracks.find(
    (t) =>
      t.kind === 'audio' &&
      !t.locked &&
      !t.clips.some((c) => c.timelineIn < end && clipEnd(c) > start)
  );
  const audioTracks = timeline.tracks.filter((t) => t.kind === 'audio').length;
  const track = free ?? newTrack('audio', `A${audioTracks + 1}`);
  const link = clip.link ?? newId('link');
  return [
    ...(free ? [] : [{ op: 'addTrack' as const, track }]),
    {
      op: 'addClip',
      trackId: track.id,
      clip: { ...detachedAudioClip(clip, newId('clip')), link },
    },
    { op: 'updateClip', clipId, patch: { volume: 0, link } },
  ];
}
