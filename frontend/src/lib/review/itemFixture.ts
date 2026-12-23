// Test data for the review helpers: one applied cut waiting in Needs review, changed per test.
import type { WorkspaceEditItem } from '@scarlet/shared';

export function item(extra: Partial<WorkspaceEditItem>): WorkspaceEditItem {
  return {
    section: 'needs_review',
    itemType: 'applied_edit',
    branch: 'main',
    threadId: 'thread',
    threadTitle: 'Tighten',
    changeId: 'change',
    spot: 0,
    label: 'Cut a pause',
    range: { start: 1, end: 2 },
    status: 'applied',
    ...extra,
  };
}
