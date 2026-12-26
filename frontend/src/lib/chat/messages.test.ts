import { describe, expect, it } from 'vitest';
import type { Task, TaskEvent } from '@scarlet/shared';
import type { Change } from '@scarlet/timeline';
import { chatThreads } from './chatState.js';
import { questionChoices, threadEntries } from './messages.js';

function task(extra: Partial<Task> = {}): Task {
  return {
    id: 'tsk_1',
    projectId: 'prj_1',
    kind: 'edit',
    agent: 'claude',
    instruction: 'Cut the intro',
    context: {},
    state: 'done',
    createdBy: { type: 'human', id: 'usr_1', name: 'Sam' },
    hostId: null,
    changeIds: [],
    question: null,
    createdAt: '2026-12-22T10:00:00.000Z',
    ...extra,
  } as Task;
}

const change = {
  id: 'chg_1',
  projectId: 'prj_1',
  taskId: 'tsk_1',
  fromVersion: 'ver_0',
  toVersion: 'ver_1',
  description: 'Removed the intro',
  author: { type: 'agent', id: 'claude', name: 'claude' },
  noteIds: [],
  ranges: [{ start: 0, end: 4 }],
  state: 'approved',
  createdAt: '2026-12-22T10:00:05.000Z',
} as unknown as Change;

function entries(t: Task, events: TaskEvent[] = [], changes: Change[] = []) {
  const [thread] = chatThreads({ tasks: [t], events: {}, changes }, 'main');
  return threadEntries(thread, { [t.id]: events });
}

const progress = (text: string, data: Record<string, unknown> = {}): TaskEvent => ({
  type: 'log',
  text,
  data: { kind: 'editor_progress', ...data },
});

describe('threadEntries', () => {
  it('reads as request, progress, reply and the change', () => {
    const got = entries(
      task({ summary: 'I removed the intro.', changeIds: ['chg_1'] }),
      [progress('Reading the transcript')],
      [change]
    );
    expect(got.map((e) => e.kind)).toEqual(['request', 'progress', 'reply', 'change']);
    expect(got[0]).toMatchObject({ text: 'Cut the intro' });
    expect(got[2]).toMatchObject({ text: 'I removed the intro.' });
  });

  it("shows the engine's second pass as its own work, not as something the person said", () => {
    const context = { finalReview: true, message: 'Final check', checksTaskId: 'tsk_0' } as const;
    const got = entries(task({ context, state: 'running' }));
    expect(got.map((e) => e.kind)).toEqual(['progress', 'status']);
    expect(got[0]).toMatchObject({ text: 'Double-checking the edit' });
  });

  it('keeps only the latest of a counting line', () => {
    const got = entries(task({ state: 'running' }), [
      progress('Checked 1 picture', { reviewCounter: 'pictures', count: 1 }),
      progress('Checked 10 pictures', { reviewCounter: 'pictures', count: 10 }),
    ]);
    expect(got.filter((e) => e.kind === 'progress')).toMatchObject([
      { text: 'Checked 10 pictures' },
    ]);
    expect(got.at(-1)).toMatchObject({ kind: 'status', text: 'Working', cancel: true });
  });

  it('marks the question still waiting and offers its choices', () => {
    const t = task({ state: 'waiting_for_user', question: 'Which take?' });
    const events: TaskEvent[] = [
      { type: 'question', text: 'Which take?', data: { choices: ['First', 'Second'] } },
    ];
    expect(entries(t, events).find((e) => e.kind === 'question')).toMatchObject({ pending: true });
    expect(questionChoices(t, events)).toEqual(['First', 'Second']);
  });

  it('shows the pending question even before its event arrives', () => {
    const t = task({ state: 'waiting_for_user', question: 'Which take?' });
    expect(entries(t).filter((e) => e.kind === 'question')).toHaveLength(1);
  });

  it('offers to retry a failed request with the reason', () => {
    const got = entries(task({ state: 'failed', error: 'boom\nUsage limit reached' }));
    expect(got.at(-1)).toMatchObject({
      kind: 'status',
      text: 'Usage limit reached',
      tone: 'danger',
      recover: 'retry',
      cancel: false,
    });
  });
});
