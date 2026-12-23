// Which clips are one thing to the editor, and the ops that link them. Two kinds of link: the engine's stored `link`
// (clips that share one are one shot, which the engine's edits keep together: Scarlet links.ts), and, ported from
// OpenLTXUI (run_ltx2 frontend/src/lib/timeline/linked.ts), a picture and a sound of the same recording that play it in
// sync over the same time, which selection takes together.
import {
  clipEnd,
  detachedAudioClip,
  findClipLocation,
  linkedPartners,
  newId,
  type MediaAsset,
  type MediaClip,
  type Timeline,
  type TimelineOp,
  type TrackKind,
} from '@scarlet/timeline';
import { newTrack } from './edits';

interface Placed {
  clip: MediaClip;
  kind: TrackKind;
}

/** The source time a clip would show at timeline zero: equal for two clips in sync. */
function lead(clip: MediaClip): number {
  return clip.reverse
    ? clip.sourceOut + clip.timelineIn * clip.speed
    : clip.sourceIn - clip.timelineIn * clip.speed;
}

function inSync(a: MediaClip, b: MediaClip, fps: number): boolean {
  if (a.mediaId !== b.mediaId || a.speed !== b.speed || !a.reverse !== !b.reverse) return false;
  if (a.timelineIn >= clipEnd(b) - 1e-6 || b.timelineIn >= clipEnd(a) - 1e-6) return false;
  // A ramp or a held frame has no single clock: only the very same placement is in sync.
  if (a.speedKeyframes?.length || b.speedKeyframes?.length || a.freezeFrame || b.freezeFrame) {
    return a.timelineIn === b.timelineIn && a.sourceIn === b.sourceIn;
  }
  return Math.abs(lead(a) - lead(b)) <= (0.5 / fps) * a.speed;
}

function mediaClips(timeline: Timeline): Map<string, Placed> {
  const found = new Map<string, Placed>();
  for (const track of timeline.tracks) {
    for (const clip of track.clips) {
      if (clip.kind === 'media') found.set(clip.id, { clip, kind: track.kind });
    }
  }
  return found;
}

/** `ids` with every clip linked to one of them, directly or through another. Ids on no track are dropped. */
export function expandWithLinkedClips(
  ids: Iterable<string>,
  timeline: Timeline,
  fps: number
): Set<string> {
  const all = new Set(timeline.tracks.flatMap((t) => t.clips.map((c) => c.id)));
  const media = mediaClips(timeline);
  const expanded = new Set([...ids].filter((id) => all.has(id)));
  const queue = [...expanded];
  while (queue.length) {
    const id = queue.pop()!;
    const at = findClipLocation(timeline, id);
    for (const partner of at ? linkedPartners(timeline, at.clip) : []) {
      if (expanded.has(partner.clip.id)) continue;
      expanded.add(partner.clip.id);
      queue.push(partner.clip.id);
    }
    const from = media.get(id);
    if (!from) continue;
    for (const [id, to] of media) {
      if (expanded.has(id) || from.kind === to.kind || !inSync(from.clip, to.clip, fps)) continue;
      expanded.add(id);
      queue.push(id);
    }
  }
  return expanded;
}

/**
 * What a click selects with Linked selection on: `clipId` and the clips that share its stored link, as Final Cut
 * selects a clip with its linked items only. A picture and sound merely in sync are separate clips to a click, so one
 * unlinked with Ctrl+L is selected alone.
 */
export function linkGroup(clipId: string, timeline: Timeline): string[] {
  const at = findClipLocation(timeline, clipId);
  return at ? [clipId, ...linkedPartners(timeline, at.clip).map((p) => p.clip.id)] : [clipId];
}

/** The clips linked to `clipId`, without itself. */
export function linkedClipIds(clipId: string, timeline: Timeline, fps: number): string[] {
  const all = expandWithLinkedClips([clipId], timeline, fps);
  all.delete(clipId);
  return [...all];
}

const relink = (clipId: string, link: string | null): TimelineOp => ({
  op: 'updateClip',
  clipId,
  patch: { link },
});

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
  if (!ops.length) return ops;
  const left = new Map<string, string>();
  for (const id of selected) {
    const at = findClipLocation(timeline, id);
    for (const partner of at ? linkedPartners(timeline, at.clip) : []) {
      const { id: other, link } = partner.clip;
      if (link && !selected.includes(other)) left.set(other, link);
    }
  }
  if (!left.size) return ops;
  const ids = [...left.keys()];
  return [
    ...ids.map((id) => relink(id, null)),
    ...ops,
    ...ids.map((id) => relink(id, left.get(id)!)),
  ];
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
