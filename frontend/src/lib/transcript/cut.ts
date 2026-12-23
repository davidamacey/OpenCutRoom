// "Cut these": the editor's own removal, saved through the engine's change route. A person's `autoApprove` save with
// no task applies at once (Scarlet apps/server/src/services/changes/propose.ts), and the history undoes it.
import type { ScarletClient } from '@scarlet/shared';
import { rippleOps, type TimeRange } from './wordRanges.js';

export async function applyCut(
  client: Pick<ScarletClient, 'proposeChangeSummary'>,
  projectId: string,
  fromVersion: string,
  ranges: readonly TimeRange[],
  description: string
): Promise<void> {
  const result = await client.proposeChangeSummary(projectId, {
    fromVersion,
    ops: rippleOps(ranges),
    description,
    autoApprove: true,
  });
  if (result.notApplied) throw new Error(result.notApplied.reason);
}
