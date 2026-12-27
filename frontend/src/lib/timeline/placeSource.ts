// Putting a source on the timeline: Insert, Overwrite and Append from the source monitor, and a drop from the bin.
import { findClipLocation, type MediaAsset, type Timeline } from '@scarlet/timeline';
import type { TimelineController } from './controller.svelte';
import { newTrack, type TrackTarget } from './edits';
import {
  destination,
  dropStart,
  placeOps,
  soundDestination,
  sourceSpan,
  trackEnd,
  trackKindFor,
  type Placement,
  type PlaceMode,
} from './placement';
import { snapPoints } from './snap';
import { toast } from '#lib/stores/toast.svelte.js';

const assetOf = (controller: TimelineController, mediaId: string): MediaAsset | undefined =>
  controller.session.project?.media.find((m) => m.id === mediaId);

/**
 * Put the file open in the source monitor (its marked stretch, else all of it) on the timeline: Insert or Overwrite
 * at the timeline's in mark, else the playhead; Append after the last clip of its track. It goes on the track of a
 * selected clip of the right kind, else the first such track.
 */
export async function placeSource(
  controller: TimelineController,
  mode: PlaceMode | 'append'
): Promise<boolean> {
  const { session } = controller;
  const asset = session.sourceMediaId ? assetOf(controller, session.sourceMediaId) : undefined;
  if (!asset) {
    toast.error('Open a file in the source monitor first.');
    return false;
  }
  const base = await controller.ensureTimeline();
  if (!base) return false;
  const selectedTrack = session.selectedClipIds
    .map((id) => findClipLocation(base, id)?.track)
    .find((t) => t?.kind === trackKindFor(asset));
  const target = destination(base, asset, selectedTrack?.id);
  const span = sourceSpan(asset, session.source.marksOf(asset.id));
  if (!target || !span) {
    toast.error(`${asset.name} has nothing to place yet.`);
    return false;
  }
  const at =
    mode === 'append' ? trackEnd(base, target) : (session.range?.start ?? session.playhead);
  const laid = mode === 'append' ? 'overwrite' : mode;
  const placement: Placement = {
    asset,
    span,
    at,
    target,
    mode: laid,
    ...soundFor(controller, base, at, span.sourceOut - span.sourceIn, laid),
  };
  return lay(controller, placement, mode === 'append' ? 'Append' : undefined);
}

/** With sound placed apart, the audio track it goes on. */
function soundFor(
  controller: TimelineController,
  base: Timeline,
  at: number,
  duration: number,
  mode: PlaceMode
): Pick<Placement, 'sound'> {
  if (!controller.soundApart) return {};
  // An insert moves the clips after `at` out of its way, so only one playing across that point is in it.
  const end = mode === 'insert' ? at : at + duration;
  return { sound: soundDestination(base, { start: at, end }) };
}

/** Save a placement, select the new clip and move the playhead to its end, as editors expect after an edit. */
async function lay(
  controller: TimelineController,
  placement: Placement,
  verb?: string
): Promise<boolean> {
  const base = controller.base;
  if (!base) return false;
  const { ops, clipId } = placeOps(base, placement);
  const said = verb ?? (placement.mode === 'insert' ? 'Insert' : 'Overwrite with');
  const saved = controller.edit(ops, `${said} ${placement.asset.name}`);
  if (!saved) return false;
  controller.select(clipId);
  const { span, at } = placement;
  controller.session.seek(at + span.sourceOut - span.sourceIn);
  return saved;
}

/** Where the dragged file would land `x` pixels into `laneId`, or null where it cannot go. */
function dropPlan(
  controller: TimelineController,
  laneId: string,
  x: number,
  mode: PlaceMode
): { placement: Placement; snapLine: number | null } | null {
  const base = controller.base;
  const asset = controller.mediaDrag ? assetOf(controller, controller.mediaDrag) : undefined;
  const lane = controller.lanes.find((l) => l.id === laneId);
  if (!base || !asset || !lane || lane.kind !== trackKindFor(asset)) return null;
  const span = sourceSpan(asset, controller.session.source.marksOf(asset.id));
  if (!span) return null;
  const points = controller.snapping ? snapPoints(base, [], controller.snapTimes(base)) : null;
  const { at, snapLine } = dropStart(
    x,
    controller.pps,
    span.sourceOut - span.sourceIn,
    points,
    controller.beatTimes(base)
  );
  const target: TrackTarget = lane.track
    ? { trackId: lane.track.id }
    : { create: newTrack(lane.kind, lane.name) };
  const duration = span.sourceOut - span.sourceIn;
  const sound = soundFor(controller, base, at, duration, mode);
  return { placement: { asset, span, at, target, mode, ...sound }, snapLine };
}

/** Show where the dragged file would land; false where it cannot be dropped. */
export function hoverDrop(controller: TimelineController, laneId: string, x: number): boolean {
  // Where it lands is the same for an insert.
  const plan = dropPlan(controller, laneId, x, 'overwrite');
  const p = plan?.placement;
  controller.dropGhost = p
    ? { laneId, start: p.at, end: p.at + p.span.sourceOut - p.span.sourceIn }
    : null;
  controller.snapLine = plan?.snapLine ?? null;
  return !!plan;
}

/** Drop the dragged file: Overwrite, or Insert with Ctrl or Cmd held. */
export async function drop(
  controller: TimelineController,
  laneId: string,
  x: number,
  insert: boolean
): Promise<boolean> {
  const plan = dropPlan(controller, laneId, x, insert ? 'insert' : 'overwrite');
  controller.endMediaDrag();
  if (!plan) {
    toast.error('Drop pictures on a video track and sound on an audio track.');
    return false;
  }
  return lay(controller, plan.placement);
}
