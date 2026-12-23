// The `updateClip` patch that turns one version of a clip into another.
import { sameJson, type Clip, type TimelineOp } from '@scarlet/timeline';

/** Nothing when the clips are alike. A field the new clip lost is sent as null, which the engine reads as removed. */
export function updateOps(before: Clip, after: Clip): TimelineOp[] {
  const from = before as Record<string, unknown>;
  const to = after as Record<string, unknown>;
  const patch: Record<string, unknown> = {};
  for (const key of new Set([...Object.keys(from), ...Object.keys(to)])) {
    if (key === 'id' || key === 'kind' || sameJson(from[key], to[key])) continue;
    patch[key] = to[key] ?? null;
  }
  return Object.keys(patch).length ? [{ op: 'updateClip', clipId: before.id, patch }] : [];
}
