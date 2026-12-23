// The two ways the timeline writes: saving ops and stepping through history. The engine does the merging.
import type { ScarletClient } from '@scarlet/shared';
import type { Project, TimelineOp } from '@scarlet/timeline';
import { engineError } from '#lib/engine/client.js';
import { redoTarget, undoTarget } from './history';

export type TimelineEngine = Pick<
  ScarletClient,
  'proposeChangeSummary' | 'versions' | 'historyEdit'
>;

export type SaveResult = { ok: true } | { ok: false; message: string };

/**
 * Save the editor's own ops, made on `fromVersion`, applied at once. When the video has moved on since, the engine
 * merges the ops onto it, or refuses the save and keeps nothing. No branch is named: with one, it refuses any
 * version that is no longer the head without trying to merge. Every editor save goes through here.
 */
export async function saveOps(
  engine: Pick<TimelineEngine, 'proposeChangeSummary'>,
  projectId: string,
  fromVersion: string,
  ops: TimelineOp[],
  description: string
): Promise<SaveResult> {
  try {
    const result = await engine.proposeChangeSummary(projectId, {
      fromVersion,
      ops,
      description,
      autoApprove: true,
    });
    // A 2xx can still be a refusal: the merge met a conflict and the change was kept unapplied
    // (Scarlet apps/server/src/services/changes/propose.ts).
    if (result.notApplied) return { ok: false, message: result.notApplied.reason };
    return { ok: true };
  } catch (e) {
    return { ok: false, message: engineError(e) };
  }
}

export async function historyStep(
  engine: TimelineEngine,
  project: Pick<Project, 'id' | 'head' | 'branch' | 'branchId'>,
  step: 'undo' | 'redo'
): Promise<SaveResult> {
  const nothing = { ok: false as const, message: `Nothing to ${step}.` };
  if (!project.head) return nothing;
  try {
    const { versions } = await engine.versions(project.id);
    const target = (step === 'undo' ? undoTarget : redoTarget)(versions, project.head);
    if (!target) return nothing;
    await engine.historyEdit(project.id, target, 'revert', project.head, project.branch ?? 'main', {
      branchId: project.branchId,
    });
    return { ok: true };
  } catch (e) {
    return { ok: false, message: engineError(e) };
  }
}
