// Replace and fit to fill, as Final Cut's Replace edits: the source open in the monitor takes a clip's place, keeping
// the clip's length and effects. Replace plays it from its in mark at the clip's speed; fit to fill sets the speed so
// the whole marked stretch plays in the clip's time (or in a gap's, or a marked range's).
import {
  clipEnd,
  findClipLocation,
  isCompoundId,
  linkedPartners,
  type MediaAsset,
  type MediaClip,
  type TimeRange,
  type Timeline,
  type TimelineOp,
  type Track,
} from '@scarlet/timeline';
import type { TimelineController } from './controller.svelte';
import type { TrackTarget } from './edits';
import { linkGroup } from './linked';
import { EPSILON } from './overlap';
import { updateOps } from './patch';
import {
  destination,
  placeOps,
  soundDestination,
  sourceSpan,
  trackKindFor,
  type SourceMarks,
  type SourceSpan,
} from './placement';
import { RANGES } from '#lib/inspector/numbers.js';
import { lockedMessage } from '#lib/engine/errors.js';
import { toast } from '#lib/stores/toast.svelte.js';

export type FitMode = 'replace' | 'fit';
export type Fitted = { ops: TimelineOp[] } | { problem: string };

const VERB: Record<FitMode, string> = { replace: 'Replace with', fit: 'Fit to fill with' };

/** The speed that plays `seconds` of a source in `length` seconds, or why the engine would refuse it. */
function fitSpeed(seconds: number, length: number, name: string): number | string {
  const speed = seconds / length;
  const { min, max } = RANGES.speed;
  if (speed >= min - EPSILON && speed <= max + EPSILON) return Math.min(max, Math.max(min, speed));
  return `Fitting ${name} would play it at ${Number(speed.toFixed(2))}x; the engine allows ${min}x to ${max}x.`;
}

/** Why `asset` can't take this clip's place on its track. */
function unsuited(asset: MediaAsset, track: Track, clip: MediaClip): string | null {
  if (track.locked) return lockedMessage(track.name);
  if (track.kind === 'video' && asset.kind === 'audio') {
    return `${asset.name} is sound and can't go on a picture track.`;
  }
  // A silent picture whose sound plays elsewhere needs none; a sound clip does.
  if (track.kind === 'audio' && !(asset.kind !== 'image' && asset.hasAudio) && clip.volume > 0) {
    return `${asset.name} has no sound for ${track.name}. Unlink the sound first.`;
  }
  return null;
}

/** The part of `asset` that `clip` comes to play, or why there is none. */
function retaken(
  clip: MediaClip,
  lead: MediaClip,
  asset: MediaAsset,
  span: SourceSpan,
  mode: FitMode
): Partial<MediaClip> | string {
  const still = asset.kind === 'image';
  const length = clipEnd(clip) - clip.timelineIn;
  let sourceIn: number;
  let sourceOut: number;
  let speed = clip.speed;
  if (mode === 'replace') {
    // The same stretch of source gives the same length, whatever the speed or ramp.
    sourceIn = still ? 0 : span.sourceIn + (clip.sourceIn - lead.sourceIn);
    sourceOut = sourceIn + (clip.sourceOut - clip.sourceIn);
  } else if (still) {
    [sourceIn, sourceOut, speed] = [0, length, 1];
  } else {
    const fitted = fitSpeed(
      span.sourceOut - span.sourceIn,
      clipEnd(lead) - lead.timelineIn,
      asset.name
    );
    if (typeof fitted === 'string') return fitted;
    speed = fitted;
    sourceIn = span.sourceIn + (clip.timelineIn - lead.timelineIn) * speed;
    sourceOut = sourceIn + length * speed;
  }
  const end = still ? Infinity : (asset.duration ?? asset.graphic?.duration ?? 0);
  if (sourceIn < -EPSILON || sourceOut > end + EPSILON) {
    const have = Math.max(0, end - sourceIn).toFixed(1);
    return `${asset.name} has ${have} s from there, and the clip needs ${(sourceOut - sourceIn).toFixed(1)} s. Use Fit to fill, or mark earlier.`;
  }
  return { mediaId: asset.id, sourceIn: Math.max(0, sourceIn), sourceOut, speed };
}

/**
 * The ops that put `asset` in `clipId`'s place, and in its linked clips of the same recording: their length, effects
 * and place stay. A speed ramp stays on a replace and comes off a fit, as does a freeze frame.
 */
export function replaceOps(
  timeline: Timeline,
  clipId: string,
  asset: MediaAsset,
  marks: SourceMarks | undefined,
  mode: FitMode
): Fitted {
  const at = findClipLocation(timeline, clipId);
  if (at?.clip.kind !== 'media') return { problem: 'Only a clip of a file can be replaced.' };
  const lead = at.clip;
  if (isCompoundId(lead.mediaId)) {
    return { problem: 'A compound clip can’t be replaced. Open it and replace a clip inside.' };
  }
  const span = sourceSpan(asset, marks);
  if (!span) return { problem: `${asset.name} has nothing marked to use.` };
  const together = [
    { clip: lead, track: at.track },
    ...linkedPartners(timeline, lead).flatMap(({ clip, track }) =>
      clip.kind === 'media' && clip.mediaId === lead.mediaId ? [{ clip, track }] : []
    ),
  ];
  const ops: TimelineOp[] = [];
  for (const { clip, track } of together) {
    const problem = unsuited(asset, track, clip);
    if (problem) return { problem };
    const patch = retaken(clip, lead, asset, span, mode);
    if (typeof patch === 'string') return { problem: patch };
    const after: MediaClip = { ...clip, ...patch };
    // What belonged to the old recording goes: a saved shot of it, and a fit's ramp and freeze frame.
    if (clip.mediaId !== asset.id) delete after.shot;
    if (mode === 'fit') {
      delete after.speedKeyframes;
      delete after.freezeFrame;
    }
    ops.push(...updateOps(clip, after));
  }
  return { ops };
}

/** The ops that lay the marked stretch of `asset` over `range` of a track, at the speed that fills it. */
export function fillOps(
  timeline: Timeline,
  asset: MediaAsset,
  marks: SourceMarks | undefined,
  range: TimeRange,
  target: TrackTarget,
  sound?: TrackTarget
): Fitted {
  const length = range.end - range.start;
  const still = asset.kind === 'image';
  const span = still ? { sourceIn: 0, sourceOut: length } : sourceSpan(asset, marks);
  if (!span || length <= EPSILON) return { problem: `${asset.name} has nothing marked to use.` };
  const speed = fitSpeed(span.sourceOut - span.sourceIn, length, asset.name);
  if (typeof speed === 'string') return { problem: speed };
  const { ops } = placeOps(timeline, {
    asset,
    span,
    at: range.start,
    mode: 'overwrite',
    target,
    sound,
  });
  return {
    ops: ops.map((op) =>
      op.op === 'overwriteClip' ? { ...op, clip: { ...op.clip, speed } as MediaClip } : op
    ),
  };
}

/** Where fit to fill puts a source when no clip is picked: the selected gap, else the marked range. */
function filled(
  controller: TimelineController,
  base: Timeline,
  asset: MediaAsset,
  marks: SourceMarks | undefined
): Fitted {
  const { selectedGap, session } = controller;
  const range = selectedGap ?? session.range;
  if (!range) return { problem: 'Select a clip or a gap, or mark a range.' };
  const target = destination(base, asset, selectedGap?.trackId);
  if (!target) return { problem: `${asset.name} can't go on that track.` };
  const track = 'trackId' in target && base.tracks.find((t) => t.id === target.trackId);
  if (track && track.locked) return { problem: lockedMessage(track.name) };
  const apart = controller.soundApart && trackKindFor(asset) === 'video';
  const sound = apart ? soundDestination(base, range) : undefined;
  return fillOps(base, asset, marks, range, target, sound);
}

/**
 * Replace the clip `clipId`, else the one selected (with its linked clips), by the source in the monitor; fit to fill
 * also takes a selected gap or a marked range. One undoable edit.
 */
export async function replaceWithSource(
  controller: TimelineController,
  mode: FitMode,
  clipId?: string
): Promise<void> {
  const { session, base, media } = controller;
  const asset = session.sourceMediaId ? media.get(session.sourceMediaId) : undefined;
  if (!asset) {
    toast.error('Open a file in the source monitor first.');
    return;
  }
  if (!base) return;
  const marks = session.source.marksOf(asset.id);
  const [first, ...rest] = session.selectedClipIds;
  const one = first && rest.every((id) => linkGroup(first, base).includes(id)) ? first : undefined;
  // From a picture and its sound, the picture leads.
  const lead =
    clipId ??
    session.selectedClipIds.find((id) => findClipLocation(base, id)?.track.kind === 'video') ??
    one;
  let fitted: Fitted;
  if (!clipId && session.selectedClipIds.length && !one) {
    fitted = { problem: 'Select one clip to replace.' };
  } else if (lead) {
    fitted = replaceOps(base, lead, asset, marks, mode);
  } else if (mode === 'fit') {
    fitted = filled(controller, base, asset, marks);
  } else {
    fitted = { problem: 'Select a clip to replace.' };
  }
  if ('problem' in fitted) toast.error(fitted.problem);
  else if (fitted.ops.length) await controller.commit(fitted.ops, `${VERB[mode]} ${asset.name}`);
}
