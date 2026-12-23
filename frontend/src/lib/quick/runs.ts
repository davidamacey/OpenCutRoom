// The chats that quick actions started, read from the project's own tasks, so they are there after a reload.
import { requestText, type Task, type Thread } from '@scarlet/shared';
import { actionOfRequest, type QuickAction } from './actions.js';

export interface QuickRun {
  action: QuickAction;
  thread: Thread;
}

/** The runs among `threads`, in the order given (`chatThreads` puts the latest first). */
export function quickRuns(threads: readonly Thread[], limit: number): QuickRun[] {
  const runs: QuickRun[] = [];
  for (const thread of threads) {
    const first = thread.tasks[0];
    const action = first && actionOfRequest(requestText(first));
    if (action) runs.push({ action, thread });
    if (runs.length === limit) break;
  }
  return runs;
}

export interface RunState {
  label: string;
  chip: string;
  /** Still at work or waiting on an answer: pressing the action again would queue a second run of it. */
  busy: boolean;
}

export function runState(thread: Thread): RunState {
  if (thread.status === 'working') return { label: 'Working', chip: 'chip-accent', busy: true };
  if (thread.status === 'done') return { label: 'Done', chip: 'chip-success', busy: false };
  if (thread.status === 'closed') return { label: 'Closed', chip: '', busy: false };
  if (thread.needs === 'question') {
    return { label: 'Waiting for you', chip: 'chip-warn', busy: true };
  }
  if (thread.needs === 'decision') return { label: 'Needs review', chip: 'chip-warn', busy: false };
  return { label: 'Failed', chip: 'chip-danger', busy: false };
}

/** The runs a request started on other mixes (`version_create` with an instruction). */
export function mixTasks(thread: Thread, tasks: readonly Task[]): Task[] {
  const roots = new Set(thread.tasks.map((t) => t.resumeRootId ?? t.id));
  return tasks.filter((t) => {
    const from = t.context.spawnedFromTaskId;
    return from !== undefined && roots.has(from) && !thread.tasks.includes(t);
  });
}
