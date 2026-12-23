import { describe, expect, it } from 'vitest';
import type { Task, TaskEvent, WsEvent } from '@scarlet/shared';
import { HAND_EDIT } from '#lib/timeline/handEdit.js';
import { applyChatEvent, chatThreads, emptyChat } from './chatState.js';

export function task(id: string, extra: Partial<Task> = {}): Task {
  return {
    id,
    projectId: 'prj_1',
    kind: 'edit',
    agent: 'claude',
    instruction: `do ${id}`,
    context: {},
    state: 'queued',
    createdBy: { type: 'human', id: 'usr_1', name: 'Sam' },
    hostId: null,
    changeIds: [],
    question: null,
    createdAt: `2026-12-22T10:00:0${id.slice(-1)}.000Z`,
    ...extra,
  } as Task;
}

const updated = (t: Task): WsEvent => ({ type: 'task.updated', projectId: t.projectId, task: t });
const said = (taskId: string, event: TaskEvent, projectId = 'prj_1'): WsEvent => ({
  type: 'task.event',
  projectId,
  taskId,
  event,
});

describe('applyChatEvent', () => {
  it('adds a task and then replaces it', () => {
    let data = applyChatEvent(emptyChat(), updated(task('tsk_1')), 'prj_1');
    data = applyChatEvent(data, updated(task('tsk_1', { state: 'running' })), 'prj_1');
    expect(data.tasks.map((t) => t.state)).toEqual(['running']);
  });

  it('ignores another project and helper runs', () => {
    const data = emptyChat();
    expect(applyChatEvent(data, updated(task('tsk_1', { projectId: 'prj_2' })), 'prj_1')).toBe(
      data
    );
    expect(applyChatEvent(data, updated(task('tsk_2', { kind: 'learning_check' })), 'prj_1')).toBe(
      data
    );
  });

  it('keeps conversation events once each', () => {
    const progress: TaskEvent = {
      id: 'evt_1',
      type: 'log',
      text: 'Reading',
      data: { kind: 'editor_progress' },
    };
    let data = applyChatEvent(emptyChat(), said('tsk_1', progress), 'prj_1');
    data = applyChatEvent(data, said('tsk_1', progress), 'prj_1');
    data = applyChatEvent(data, said('tsk_1', { id: 'evt_2', type: 'tool', text: 'x' }), 'prj_1');
    expect(data.events.tsk_1.map((e) => e.id)).toEqual(['evt_1']);
  });
});

/** A save the editor made by hand, as the engine stores it. */
export const handChange = (id: string) =>
  ({
    id,
    projectId: 'prj_1',
    description: 'Mute A1',
    reason: HAND_EDIT,
    author: { type: 'human', id: 'usr_1', name: 'Sam' },
    state: 'approved',
    threadId: id,
    noteIds: [],
    ranges: [],
    createdAt: '2026-12-22T11:00:00.000Z',
    updatedAt: '2026-12-22T11:00:00.000Z',
  }) as never;

describe('chatThreads', () => {
  it('starts no chat for an edit made by hand, and keeps the assistant’s', () => {
    const tasks = [task('tsk_1', { state: 'done' })];
    const imported = { ...(handChange('chg_otio') as object), reason: undefined, state: 'ready' };
    const data = { tasks, events: {}, changes: [handChange('chg_mute'), imported as never] };
    expect(chatThreads(data, undefined).map((t) => t.id)).toEqual(['chg_otio', 'tsk_1']);
  });

  it('groups a follow-up with its request and puts the newest thread first', () => {
    const tasks = [
      task('tsk_1', { state: 'done' }),
      task('tsk_2', { state: 'done' }),
      task('tsk_3', { context: { threadId: 'tsk_1' } }),
    ];
    const threads = chatThreads({ tasks, events: {}, changes: [] }, 'main');
    expect(threads.map((t) => [t.id, t.tasks.length])).toEqual([
      ['tsk_1', 2],
      ['tsk_2', 1],
    ]);
  });

  it("leaves out another version's requests", () => {
    const tasks = [task('tsk_1', { context: { branch: 'short' } })];
    expect(chatThreads({ tasks, events: {}, changes: [] }, 'main')).toEqual([]);
  });
});
