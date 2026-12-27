// Putting a drawn title on the timeline: a new one over the picture, or a changed one into its own clip. A hand edit,
// saved and undone from the timeline's history like any other.
import type { MediaAsset } from '@scarlet/timeline';
import type { EditorSession } from '#lib/editor/session.svelte.js';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';
import { retitleOps, titleOps } from './place';

export type Editing = Pick<TimelineController, 'ensureTimeline' | 'commit' | 'select'>;

export interface TitleSpot {
  /** Where a new title starts. */
  at: number;
  seconds: number;
  /** The placed title being changed. */
  clipId?: string;
}

/** False when the timeline could not take it; the controller has said why. */
export async function applyTitle(
  session: Pick<EditorSession, 'refresh'>,
  controller: Editing,
  media: MediaAsset,
  { at, seconds, clipId }: TitleSpot
): Promise<boolean> {
  // The timeline needs the new file in the project before a clip names it.
  await session.refresh();
  const base = await controller.ensureTimeline();
  if (!base) return false;
  // The drawn file is a whole number of frames, which can be a shade under what was asked.
  const length = media.duration ? Math.min(seconds, media.duration) : seconds;
  const placed = clipId
    ? { ops: retitleOps(clipId, media.id, length), clipId }
    : titleOps(base, media.id, at, length);
  const saved = await controller.commit(placed.ops, clipId ? 'Change title' : 'Add title');
  if (saved) controller.select(placed.clipId);
  return saved;
}
