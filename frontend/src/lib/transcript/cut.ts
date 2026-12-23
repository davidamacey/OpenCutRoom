// "Cut these": the editor's own removal, saved through the engine's change route. A person's `autoApprove` save with
// no task applies at once (Scarlet apps/server/src/services/changes/propose.ts), and the history undoes it.
import { saveOps, type TimelineEngine } from '#lib/timeline/save.js';
import { rippleOps, type TimeRange } from './wordRanges.js';

export async function applyCut(
  client: Pick<TimelineEngine, 'proposeChangeSummary'>,
  projectId: string,
  fromVersion: string,
  ranges: readonly TimeRange[],
  description: string
): Promise<void> {
  const result = await saveOps(client, projectId, fromVersion, rippleOps(ranges), description);
  if (!result.ok) throw new Error(result.message);
}
