// The review list: Scarlet's edit rows (`workspaceState`) sorted into its three tabs, and what each row offers.
import { requestText, type Task, type WorkspaceEditItem } from '@scarlet/shared';
import type { Change } from '@scarlet/timeline';
import { isHandEdit } from '#lib/timeline/handEdit.js';

export const REVIEW_TABS = [
  { id: 'needs_review', label: 'Needs review' },
  { id: 'working', label: 'Working' },
  { id: 'done', label: 'Done' },
] as const;
export type ReviewTab = (typeof REVIEW_TABS)[number]['id'];

const byTime = (a: WorkspaceEditItem, b: WorkspaceEditItem) => (a.at ?? -1) - (b.at ?? -1);

/** The rows the review shows: all but edits made by hand, which nobody reviews. */
export function listedItems(
  items: readonly WorkspaceEditItem[],
  changes: readonly Change[]
): WorkspaceEditItem[] {
  const hand = new Set(changes.filter(isHandEdit).map((change) => change.id));
  return items.filter((i) => !i.changeId || !hand.has(i.changeId));
}

export function groupItems(
  items: readonly WorkspaceEditItem[]
): Record<ReviewTab, WorkspaceEditItem[]> {
  const grouped: Record<ReviewTab, WorkspaceEditItem[]> = {
    needs_review: [],
    working: [],
    done: [],
  };
  // `safe_edits` is the engine's older name for part of Done.
  for (const item of items)
    grouped[item.section === 'safe_edits' ? 'done' : item.section].push(item);
  grouped.needs_review.sort(byTime);
  grouped.done.sort(byTime);
  return grouped;
}

export function itemKey(item: WorkspaceEditItem): string {
  const part = item.spot ?? (item.cutIndex === undefined ? item.taskId : `call${item.cutIndex}`);
  return `${item.itemType}/${item.threadId}/${item.changeId ?? ''}/${part ?? ''}`;
}

export interface ItemActions {
  /** The label of the button that accepts it. */
  keep?: string;
  reject?: string;
  revise: boolean;
  unkeep: boolean;
  /** An open call: cut the footage or leave it in. */
  choose: boolean;
  answer: boolean;
  /** There is a Before and an After to play. */
  compare: boolean;
}

const NONE: ItemActions = {
  revise: false,
  unkeep: false,
  choose: false,
  answer: false,
  compare: false,
};

export function actionsFor(item: WorkspaceEditItem): ItemActions {
  const compare =
    item.changeId !== undefined &&
    item.itemType !== 'todo_marker' &&
    (item.range !== undefined || item.removed !== undefined);
  const actions = { ...NONE, compare };
  switch (shownStatus(item)) {
    case 'needs_answer':
      return { ...actions, answer: true };
    case 'call_open':
      return { ...actions, choose: true };
    case 'pending_approval':
    case 'flagged':
    case 'applied':
      return { ...actions, keep: 'Keep', reject: 'Reject', revise: true };
    case 'todo':
      return { ...actions, keep: 'Done', reject: 'Reject', revise: true };
    case 'kept':
      return { ...actions, reject: 'Reject', revise: true, unkeep: item.canUnkeep === true };
    case 'call_cut':
    case 'call_kept':
      return actions;
    default:
      // Rejected, or the assistant is working on it: there is nothing to decide or to play.
      return NONE;
  }
}

const STATUS: Record<string, string> = {
  needs_answer: 'Question for you',
  up_next: 'Up next',
  queued: 'Queued',
  revising: 'Revising',
  call_open: 'Your call',
  call_cut: 'Cut',
  call_kept: 'Footage kept',
  pending_approval: 'Proposed',
  rejected: 'Rejected',
  rejecting: 'Rejecting',
  adding: 'Adding',
  todo: 'To do',
  flagged: 'Check',
  kept: 'Kept',
  applied: 'Applied',
};

export const statusLabel = (status: string): string => STATUS[status] ?? status;

/**
 * The engine records a Keep on an ordinary applied change but goes on calling the row `applied`; only `canUnkeep`,
 * which it sets for a row kept by hand, tells the two apart.
 */
export const shownStatus = (item: Pick<WorkspaceEditItem, 'status' | 'canUnkeep'>): string =>
  item.status === 'applied' && item.canUnkeep === true ? 'kept' : item.status;

const OUTCOME: Record<string, string> = {
  applied: 'Kept.',
  rebased: 'Kept, applied onto the newer cut.',
  partial: 'Kept the parts you chose.',
  sent_back: 'It overlaps a newer edit, so the assistant is redoing it.',
  conflict: 'It could not be applied to the current cut.',
};

export function outcomeMessage(outcome: string, reason?: string): string {
  const text = OUTCOME[outcome] ?? 'Saved.';
  return reason ? `${text} ${reason}` : text;
}

/**
 * The words of the message that asked for what a row shows: those of the task that made its change, else of the row's
 * own task (a waiting question). Never the row's `threadTitle`, which is the chat's first message and can ask for
 * something else.
 */
export function requestOf(
  item: WorkspaceEditItem,
  { tasks, changes }: { tasks: readonly Task[]; changes: readonly Change[] }
): string | undefined {
  const taskId = changes.find((c) => c.id === item.changeId)?.taskId ?? item.taskId;
  const task = tasks.find((t) => t.id === taskId);
  // A task the engine started on its own, or as a second pass over an edit, carries words nobody wrote.
  const written = task && task.createdBy.type !== 'scarlet' && !task.context.finalReview;
  return written ? requestText(task) : undefined;
}
