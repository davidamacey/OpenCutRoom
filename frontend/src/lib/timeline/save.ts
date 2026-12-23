// The two ways the timeline writes: saving ops and stepping through history. The engine does the merging.
import { ScarletApiError, type ScarletClient } from '@scarlet/shared';
import type { Project, ProposedOp, TimelineOp, TimeRange } from '@scarlet/timeline';
import { engineError } from '#lib/engine/client.js';
import { HAND_EDIT, isTrackSwitch } from './handEdit';
import { redoTarget, undoTarget, type VersionNode } from './history';

export type TimelineEngine = Pick<
  ScarletClient,
  'proposeChangeSummary' | 'versions' | 'historyEdit' | 'changeRecord'
>;

/** One clip dipped by a `duckUnderSpeech` step (Scarlet packages/mcp/src/music-dips.ts `DipReport`, engine patches). */
export interface MusicDip {
  clipId: string;
  dips: TimeRange[];
  speechNotUnder?: TimeRange[];
}

/** What the engine's steps did (`steps` in the 201 answer); each kind is there only where a step of it ran. */
export interface SaveSteps {
  musicDips?: MusicDip[];
  splitJoins?: unknown[];
}

/** `version`: the version the save made, when the engine said. */
export type SaveResult =
  { ok: true; steps?: SaveSteps; version?: string } | { ok: false; message: string };

/**
 * Save the editor's own ops, made on `fromVersion`, applied at once and marked as made by hand. They may hold steps the engine works out from what
 * it knows (`duckUnderSpeech` reads the transcripts, `splitJoin` the clips at a join). When the video has moved on since, the engine
 * merges the ops onto it, or refuses the save and keeps nothing. No branch is named: with one, it refuses any
 * version that is no longer the head without trying to merge. Every editor save goes through here.
 */
export async function saveOps(
  engine: Pick<TimelineEngine, 'proposeChangeSummary'>,
  projectId: string,
  fromVersion: string,
  ops: ProposedOp[],
  description: string
): Promise<SaveResult> {
  try {
    const result = await engine.proposeChangeSummary(projectId, {
      fromVersion,
      // The route takes steps too (engine patches, propose); the shared client still types its body as stored ops.
      ops: ops as TimelineOp[],
      description,
      autoApprove: true,
      reason: HAND_EDIT,
    });
    // A 2xx can still be a refusal: the merge met a conflict and the change was kept unapplied
    // (Scarlet apps/server/src/services/changes/propose.ts).
    if (result.notApplied) return { ok: false, message: engineError(result.notApplied.reason) };
    // `steps` is new with the engine patches; the client's type does not name it yet.
    const { steps } = result as { steps?: SaveSteps };
    const version = result.change?.toVersion;
    return { ok: true, ...(steps && { steps }), ...(version && { version }) };
  } catch (e) {
    return { ok: false, message: engineError(e) };
  }
}

type HistoryProject = Pick<Project, 'id' | 'head' | 'branch' | 'branchId'>;

/**
 * Undo or redo through the engine's history, against the head this page has read. Track switches stay as they are. When an assistant save moved the
 * head and its event has not arrived, the engine refuses (`cut_changed`); `reread` reads the project again and the
 * step is tried once more on the new head.
 */
export async function historyStep(
  engine: TimelineEngine,
  project: HistoryProject | null,
  step: 'undo' | 'redo',
  reread?: () => Promise<HistoryProject | null>
): Promise<SaveResult> {
  const first = await stepOnce(engine, project, step);
  if (first !== 'stale') return first;
  const fresh = reread ? await reread() : null;
  const second = fresh ? await stepOnce(engine, fresh, step) : 'stale';
  return second === 'stale' ? { ok: false, message: 'The video changed. Try again.' } : second;
}

async function stepOnce(
  engine: TimelineEngine,
  project: HistoryProject | null,
  step: 'undo' | 'redo'
): Promise<SaveResult | 'stale'> {
  const nothing = { ok: false as const, message: `Nothing to ${step}.` };
  if (!project?.head) return nothing;
  try {
    const { versions } = await engine.versions(project.id);
    const passes = async ({ changeId }: VersionNode) =>
      !!changeId && isTrackSwitch((await engine.changeRecord(changeId)).change);
    const target = await (step === 'undo' ? undoTarget : redoTarget)(
      versions,
      project.head,
      passes
    );
    if (!target) return nothing;
    await engine.historyEdit(project.id, target, 'revert', project.head, project.branch ?? 'main', {
      branchId: project.branchId,
    });
    return { ok: true };
  } catch (e) {
    if (e instanceof ScarletApiError && e.code === 'cut_changed') return 'stale';
    return { ok: false, message: engineError(e) };
  }
}
