// Split a clip at the shot changes in its picture, which the engine finds (its `picture-cuts` route; Scarlet's client
// has no method for it).
import {
  clipEnd,
  findClipLocation,
  newId,
  sourceToTimeline,
  type Timeline,
  type TimelineOp,
} from '@scarlet/timeline';
import type { TimelineController } from './controller.svelte';
import { apartFrom, linkGroup } from './linked';
import { EPSILON } from './overlap';
import { sessionFetch } from '#lib/api/http.js';
import { ENGINE_BASE } from '#lib/api/transport.js';
import { engineError, lockedMessage } from '#lib/engine/errors.js';
import { toast } from '#lib/stores/toast.svelte.js';

/** How long one ask waits for the engine to read, and how many asks are made (the route allows up to 60 s). */
const WAIT_SECONDS = 30;
const MOST_ASKS = 40;

interface PictureCuts {
  /** `at` is rounded to milliseconds; `exactAt` is not. Both are source seconds of a new picture's first frame. */
  cuts: { at: number; exactAt?: number }[];
  done: boolean;
  error?: string;
}

/**
 * The splits of `clipId` at the source times `cuts`, on the first timeline frame that shows each new picture. Linked
 * clips are split with it, but for those not in `selected`.
 */
export function shotSplitOps(
  timeline: Timeline,
  clipId: string,
  cuts: readonly number[],
  fps: number,
  selected: readonly string[]
): TimelineOp[] {
  const clip = findClipLocation(timeline, clipId)?.clip;
  if (clip?.kind !== 'media' || clip.freezeFrame) return [];
  const margin = 0.5 / fps;
  const times = cuts
    .filter((c) => c > clip.sourceIn && c < clip.sourceOut)
    // Rounded up, short of a rounding error, so the frame before the cut stays on the left.
    .map((c) => Math.ceil(sourceToTimeline(clip, c) * fps - 1e-3) / fps)
    .filter((t) => t > clip.timelineIn + margin && t < clipEnd(clip) - margin)
    .sort((a, b) => a - b)
    .filter((t, i, all) => !i || t - all[i - 1] > EPSILON);
  let rest = clipId;
  const ops: TimelineOp[] = times.map((at) => {
    const newClipId = newId('clip');
    const op: TimelineOp = { op: 'splitClip', clipId: rest, at, newClipId };
    rest = newClipId;
    return op;
  });
  return apartFrom(timeline, selected, ops);
}

/** The shot changes of a video between two source times, asking until the engine has read all of it. */
export async function readShotCuts(
  projectId: string,
  mediaId: string,
  range: { from: number; to: number },
  fetcher: typeof fetch = sessionFetch
): Promise<number[]> {
  const url =
    `${ENGINE_BASE}/api/projects/${encodeURIComponent(projectId)}/media/${encodeURIComponent(mediaId)}` +
    `/picture-cuts?from=${range.from}&to=${range.to}&wait=${WAIT_SECONDS}`;
  for (let ask = 0; ask < MOST_ASKS; ask++) {
    const response = await fetcher(url, {
      signal: AbortSignal.timeout((WAIT_SECONDS + 15) * 1000),
    });
    const body = (await response.json().catch(() => null)) as
      (Omit<PictureCuts, 'error'> & { error?: string | { message?: string } }) | null;
    if (!response.ok || !body) {
      const said = typeof body?.error === 'object' ? body.error.message : body?.error;
      throw new Error(said ?? `The engine answered ${response.status}.`);
    }
    if (typeof body.error === 'string') throw new Error(body.error);
    if (body.done) return body.cuts.map((c) => c.exactAt ?? c.at);
  }
  throw new Error('Reading the picture took too long. Try again: what was read is kept.');
}

/** Split `clipId` at every shot change the engine finds in the stretch it plays, as one undoable edit. */
export async function splitAtShotChanges(
  controller: TimelineController,
  clipId: string,
  fetcher: typeof fetch = sessionFetch
): Promise<void> {
  const at = controller.base && findClipLocation(controller.base, clipId);
  if (!at || at.clip.kind !== 'media') return;
  if (at.track.locked) {
    toast.info(lockedMessage(at.track.name));
    return;
  }
  const { mediaId, sourceIn: from, sourceOut: to } = at.clip;
  const { projectId, project } = controller.session;
  const mix = project?.branch;
  toast.info('Looking for shot changes.');
  let cuts: number[];
  try {
    cuts = await readShotCuts(projectId, mediaId, { from, to }, fetcher);
  } catch (e) {
    toast.error(`Could not find the shot changes: ${engineError(e)}`);
    return;
  }
  // The reading can be long: the clip is taken as it is now, and only in the mix it was asked for.
  const base = controller.base;
  if (!base || controller.session.project?.branch !== mix) return;
  const picked = controller.linking ? linkGroup(clipId, base) : [clipId];
  const ops = shotSplitOps(base, clipId, cuts, controller.fps, picked);
  if (!ops.length) toast.info('No shot change was found in this clip.');
  else await controller.commit(ops, 'Split at shot changes');
}
