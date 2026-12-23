// Applies a new version of the cut to the running stream in place, the way Scarlet's CutStream does for a save while
// it plays: sections that didn't change keep their decoded bytes, the playhead keeps going, and only changed sections
// are read again. When the edit touches what is playing now, the caller reopens the stream instead.
import { clipEnd, type MediaAsset, type Project, type Timeline } from '@scarlet/timeline';
import type { CutStreamSession } from '#lib/scarlet/cutStream.js';
import { planLiveEditTransition, SECTION_ALIGN_EPS } from '#lib/scarlet/liveEditUpdate.js';
import { versionLoader } from './stream.js';

/** What a live update left behind that a later pause or seek has to answer for. */
export interface LiveEdit {
  /** Something changed before the section that was playing: earlier media in the decoder is stale. */
  dirtyBehind: boolean;
  /** Timeline seconds from which the decoder's media is current. */
  safeFrom: number;
}

export interface LiveUpdateInput {
  stream: CutStreamSession;
  video: HTMLVideoElement;
  project: Project;
  /** The version the stream plays now. */
  shown: Timeline;
  next: Timeline;
  live: LiveEdit | null;
  windows: boolean;
  rate: number;
}

/** The transfer of the first visible HDR clip, as Scarlet's `timelineHdr` (hdrPreview.tsx, a React file) finds it. */
function hdrOf(media: readonly MediaAsset[], timeline: Timeline): string | undefined {
  const hdr = new Map(
    media.filter((m) => m.kind === 'video' && m.color?.hdr).map((m) => [m.id, m.color!.hdr])
  );
  if (!hdr.size) return undefined;
  for (const track of timeline.tracks) {
    if (track.kind !== 'video' || track.hidden) continue;
    for (const clip of track.clips) {
      if (
        clip.kind === 'media' &&
        clip.enabled !== false &&
        clip.opacity !== 0 &&
        hdr.has(clip.mediaId) &&
        clipEnd(clip) > clip.timelineIn
      )
        return hdr.get(clip.mediaId);
    }
  }
  return undefined;
}

/** Patch the running stream to `next`. Returns the new live state, or null when the stream must be reopened. */
export function applyLiveEdit(input: LiveUpdateInput): { live: LiveEdit; duration: number } | null {
  const { stream, video, project, shown, next, live, windows, rate } = input;
  if (!stream.update || !stream.canLiveUpdate?.() || video.paused || video.ended) return null;
  const media = project.media ?? [];
  const plan = planLiveEditTransition({
    oldTimeline: shown,
    newTimeline: next,
    settings: project.settings,
    playhead: stream.sourceTime(),
    playbackRate: rate,
    mode: 'stream',
    oldRanges: stream.currentRanges?.(),
    currentBuffered: stream.isCurrentReady?.() ?? video.readyState >= 2,
    hdrChanged: hdrOf(media, shown) !== hdrOf(media, next),
    currentClockShift: stream.clockShift?.() ?? 0,
  });
  if (plan.kind !== 'seamless') return null;
  stream.update(plan.newRanges, versionLoader(project, next.version, windows), {
    delta: plan.delta,
    changedAfter: plan.changedAfter,
    currentNewIndex: plan.currentNewIndex,
  });
  const playingFrom = plan.newRanges[plan.currentNewIndex]!.start;
  const before = live ? live.safeFrom + plan.delta : 0;
  return {
    live: {
      dirtyBehind: (live?.dirtyBehind ?? false) || plan.dirtyBehind,
      safeFrom: plan.dirtyBehind ? Math.max(before, playingFrom) : before,
    },
    duration: plan.newRanges.at(-1)!.end,
  };
}

/**
 * After live edits the decoder's clock can be shifted, and media behind the edit can be stale. A pause (no target) or
 * a seek to `target` then needs a clean stream.
 */
export function needsReopen(stream: CutStreamSession, live: LiveEdit, target?: number): boolean {
  if (Math.abs(stream.clockShift?.() ?? 0) > SECTION_ALIGN_EPS) return true;
  if (!live.dirtyBehind) return false;
  return target === undefined || target < live.safeFrom - SECTION_ALIGN_EPS;
}
