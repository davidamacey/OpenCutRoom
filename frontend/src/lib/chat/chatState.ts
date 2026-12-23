// What the chat holds of a project, and how engine events change it. Grouping into threads is Scarlet's
// (`buildThreads`, `filterBranchReview` in `@scarlet/shared`).
import {
  buildThreads,
  filterBranchReview,
  isAsideTask,
  type Task,
  type TaskEvent,
  type Thread,
  type WsEvent,
} from '@scarlet/shared';
import type { Change } from '@scarlet/timeline';
import { isHandEdit } from '#lib/timeline/handEdit.js';

export interface ChatData {
  tasks: Task[];
  events: Record<string, TaskEvent[]>;
  changes: Change[];
}

export const emptyChat = (): ChatData => ({ tasks: [], events: {}, changes: [] });

/** The events the chat shows, the same set the engine returns with `events=conversation`. */
export function isConversationEvent(event: TaskEvent): boolean {
  return (
    event.type === 'question' ||
    event.type === 'answer' ||
    (event.type === 'log' && event.data?.kind === 'editor_progress')
  );
}

function upsert<T extends { id: string }>(list: T[], item: T): T[] {
  const at = list.findIndex((existing) => existing.id === item.id);
  return at < 0 ? [...list, item] : list.with(at, item);
}

/** The data after an event; the same object when the event changes nothing here. Applying an event twice is safe. */
export function applyChatEvent(data: ChatData, event: WsEvent, projectId: string): ChatData {
  switch (event.type) {
    case 'task.updated':
      if (event.projectId !== projectId || isAsideTask(event.task)) return data;
      return { ...data, tasks: upsert(data.tasks, event.task) };
    case 'task.event': {
      if (event.projectId !== projectId || !isConversationEvent(event.event)) return data;
      const previous = data.events[event.taskId] ?? [];
      if (event.event.id && previous.some((e) => e.id === event.event.id)) return data;
      return { ...data, events: { ...data.events, [event.taskId]: [...previous, event.event] } };
    }
    case 'change.updated':
      if (event.projectId !== projectId) return data;
      return { ...data, changes: upsert(data.changes, event.change) };
    default:
      return data;
  }
}

/** The conversations of one version of the video, most recently active first. An edit made by hand is none. */
export function chatThreads(data: ChatData, branch: string | undefined): Thread[] {
  const changes = data.changes.filter((change) => !isHandEdit(change));
  const scoped = filterBranchReview({ tasks: data.tasks, changes, notes: [] }, branch);
  return buildThreads(scoped).sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
}
