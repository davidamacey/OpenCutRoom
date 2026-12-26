// One thread as the lines the chat shows. All text from the engine or a model is untrusted and rendered as text.
import {
  offersExport,
  questionChoicesOf,
  requestText,
  taskRecoveryAction,
  type Task,
  type TaskEvent,
  type Thread,
} from '@scarlet/shared';
import type { Change } from '@scarlet/timeline';

export type ChatEntry = { key: string } & (
  | { kind: 'request' | 'progress' | 'answer' | 'reply' | 'export'; text: string }
  | { kind: 'question'; text: string; pending: boolean; task: Task }
  | {
      kind: 'status';
      text: string;
      tone: 'info' | 'warn' | 'danger';
      task: Task;
      cancel: boolean;
      recover?: 'resume' | 'retry';
    }
  | { kind: 'change'; change: Change }
);

const ACTIVE_WORDS: Partial<Record<Task['state'], string>> = {
  queued: 'Queued',
  claimed: 'Starting',
  running: 'Working',
  waiting_for_user: 'Waiting for your answer',
};

/** Longest line of a failure shown in the chat. */
const REASON_MAX = 200;

function failureReason(task: Task): string {
  const line = (task.error ?? '').trim().split(/\r?\n/).at(-1)?.trim() ?? '';
  if (!line) return 'The assistant could not finish this request.';
  return line.length > REASON_MAX ? `${line.slice(0, REASON_MAX)}…` : line;
}

/** The answers offered with the question a task is waiting on. */
export function questionChoices(task: Task, events: readonly TaskEvent[] = []): string[] {
  if (task.state !== 'waiting_for_user') return [];
  const asked = events.findLast((e) => e.type === 'question' && e.text === task.question);
  return task.questionChoices ?? questionChoicesOf(asked?.data) ?? [];
}

function taskEntries(thread: Thread, task: Task, events: readonly TaskEvent[]): ChatEntry[] {
  const out: ChatEntry[] = [];
  const key = (part: string | number) => `${task.id}:${part}`;
  const asked = requestText(task);
  // Queued by the engine for the person who asked for it, with a message nobody typed.
  if (task.context.finalReview) {
    out.push({ key: key('check'), kind: 'progress', text: 'Double-checking the edit' });
  } else if (asked && task.createdBy.type !== 'scarlet') {
    out.push({ key: key('request'), kind: 'request', text: asked });
  }

  const pending =
    task.state === 'waiting_for_user'
      ? events.findLast((e) => e.type === 'question' && e.text === task.question)
      : undefined;
  const counters = new Map<string, number>();
  events.forEach((event, i) => {
    const id = key(event.id ?? i);
    if (event.type === 'question') {
      const open = event === pending;
      out.push({ key: id, kind: 'question', text: event.text, pending: open, task });
    } else if (event.type === 'answer') {
      out.push({ key: id, kind: 'answer', text: event.text });
    } else if (offersExport(event)) {
      out.push({ key: id, kind: 'export', text: event.text.trim() });
    } else if (event.text.trim()) {
      const entry: ChatEntry = { key: id, kind: 'progress', text: event.text.trim() };
      // A counting line ("checked 10 pictures") replaces its earlier count.
      const counter = event.data?.reviewCounter;
      const previous = typeof counter === 'string' ? counters.get(counter) : undefined;
      if (previous !== undefined) out[previous] = entry;
      else {
        if (typeof counter === 'string') counters.set(counter, out.length);
        out.push(entry);
      }
    }
  });
  if (task.state === 'waiting_for_user' && task.question && !pending) {
    out.push({
      key: key('question'),
      kind: 'question',
      text: task.question,
      pending: true,
      task,
    });
  }

  const reply = task.state === 'done' && !task.retryTaskId ? (task.reply ?? task.summary) : '';
  if (reply) out.push({ key: key('reply'), kind: 'reply', text: reply });

  const active = ACTIVE_WORDS[task.state];
  if (active) {
    const held = task.state === 'queued' && task.heldAfterFailures;
    out.push({
      key: key('status'),
      kind: 'status',
      text: held ? 'Held after repeated failures' : active,
      tone: held ? 'warn' : 'info',
      task,
      cancel: true,
    });
  } else if (task.state === 'failed' || task.state === 'cancelled') {
    const saved = thread.changes.some((c) => c.taskId === task.id);
    // Only the last attempt of a quiet thread is picked up again.
    const open = task === thread.tasks.at(-1) && !thread.active && !thread.question;
    out.push({
      key: key('status'),
      kind: 'status',
      text: task.state === 'cancelled' ? 'Stopped' : failureReason(task),
      tone: task.state === 'cancelled' ? 'warn' : 'danger',
      task,
      cancel: false,
      recover: open && !task.retryTaskId ? taskRecoveryAction(task, saved) : undefined,
    });
  }
  return out;
}

/** The thread's lines in order: each request with what followed it, then the edits it made. */
export function threadEntries(thread: Thread, events: Record<string, TaskEvent[]>): ChatEntry[] {
  const changes = thread.changes.filter((c) => !c.replacedBy);
  const entry = (change: Change): ChatEntry => ({ key: change.id, kind: 'change', change });
  const out = thread.tasks.flatMap((task) => [
    ...taskEntries(thread, task, events[task.id] ?? []),
    ...changes.filter((c) => c.taskId === task.id).map(entry),
  ]);
  const ofTask = new Set(thread.tasks.map((t) => t.id));
  return [...out, ...changes.filter((c) => !c.taskId || !ofTask.has(c.taskId)).map(entry)];
}
