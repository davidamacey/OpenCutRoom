// The keyboard's commands that move the playhead or start from what is under it: edit points, typed timecode, the
// clip's range and match frame.
import { clipEnd, isCompoundClip, sourceAt, type Clip } from '@scarlet/timeline';
import { sourceHasKeys } from '#lib/editor/source.svelte.js';
import { timecodeTarget } from '#lib/player/timecode.js';
import { toast } from '#lib/stores/toast.svelte.js';
import type { TimelineController } from './controller.svelte';
import { clipAtPlayhead, editPoints, timeBeside } from './navigate';

/** Move the playhead, bringing it into view. */
export function goTo(controller: TimelineController, time: number): void {
  controller.session.seek(time);
  showTime(controller, time);
}

export function showTime(controller: TimelineController, time: number): void {
  const x = time * controller.pps;
  if (x < controller.scrollLeft || x > controller.scrollLeft + controller.viewWidth) {
    controller.scrollLeft = Math.max(0, x - controller.viewWidth / 2);
  }
}

export function goToEdit(controller: TimelineController, step: 1 | -1): void {
  const { base, session, fps } = controller;
  if (!base) return;
  const at = timeBeside(editPoints(base), session.playhead, fps, step);
  if (at !== undefined) goTo(controller, at);
}

export function goToTimecode(controller: TimelineController, text: string): boolean {
  const time = timecodeTarget(text, controller.fps, controller.session.playhead);
  if (time === null) {
    toast.error('Type a timecode such as 1:00:00, or +10 to move forward 10 frames.');
    return false;
  }
  goTo(controller, Math.min(time, controller.duration));
  return true;
}

function underPlayhead(
  controller: TimelineController,
  wanted?: (clip: Clip) => boolean
): Clip | undefined {
  const { base, session, fps } = controller;
  if (!base) return undefined;
  return clipAtPlayhead(base, session.selectedClipIds, session.playhead, fps, wanted);
}

/** Final Cut's X: the range of the clip under the playhead, or of the whole file on the source monitor. */
export function markClip(controller: TimelineController): void {
  const { session } = controller;
  if (sourceHasKeys(session)) {
    const asset = session.project?.media.find((m) => m.id === session.sourceMediaId);
    if (asset?.duration) session.source.mark(asset.id, 0, asset.duration);
    return;
  }
  const clip = underPlayhead(controller);
  if (clip) session.range = { start: clip.timelineIn, end: clipEnd(clip) };
  else toast.info('No clip under the playhead to mark.');
}

/** Open the file of the clip under the playhead in the source monitor, at the frame the clip shows there. */
export function matchFrame(controller: TimelineController): void {
  const { session } = controller;
  const clip = underPlayhead(controller, (c) => c.kind === 'media' && !isCompoundClip(c));
  if (clip?.kind !== 'media') {
    toast.info('No clip with a source file under the playhead.');
    return;
  }
  const time = Math.max(0, sourceAt(clip, session.playhead));
  if (session.sourceMediaId === clip.mediaId) session.source.seek(time);
  else {
    session.source.cue(clip.mediaId, time, null);
    session.sourceMediaId = clip.mediaId;
  }
  session.sourceFocused = true;
}
