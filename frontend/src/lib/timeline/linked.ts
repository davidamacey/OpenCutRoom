// Which clips are one thing to the editor. Ported from OpenLTXUI (run_ltx2 frontend/src/lib/timeline/linked.ts).
// Scarlet stores no link list, so the link is read from the clips: a picture and a sound of the same recording
// that play it in sync over the same time. Removing a clip therefore leaves no reference to clean up.
import { clipEnd, type MediaClip, type Timeline, type TrackKind } from '@scarlet/timeline';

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
    const from = media.get(queue.pop()!);
    if (!from) continue;
    for (const [id, to] of media) {
      if (expanded.has(id) || from.kind === to.kind || !inSync(from.clip, to.clip, fps)) continue;
      expanded.add(id);
      queue.push(id);
    }
  }
  return expanded;
}

/** The clips linked to `clipId`, without itself. */
export function linkedClipIds(clipId: string, timeline: Timeline, fps: number): string[] {
  const all = expandWithLinkedClips([clipId], timeline, fps);
  all.delete(clipId);
  return [...all];
}
