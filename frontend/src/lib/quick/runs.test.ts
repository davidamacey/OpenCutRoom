import type { Task, Thread } from '@scarlet/shared';
import { describe, expect, it } from 'vitest';
import { instructionFor, QUICK_ACTIONS } from './actions.js';
import { mixTasks, quickRuns, runState } from './runs.js';

const beat = QUICK_ACTIONS.find((a) => a.id === 'beat-cut')!;
const sent = instructionFor(beat, {}, { range: null, clipIds: [], media: [] });
const task = (over: Partial<Task> = {}) =>
  ({ id: 't1', instruction: sent, context: {}, state: 'done', ...over }) as Task;
const thread = (over: Partial<Thread> = {}) =>
  ({ id: 't1', tasks: [task()], changes: [], status: 'done', ...over }) as Thread;

describe('quickRuns', () => {
  it('keeps the chats an action started, in order, up to the limit', () => {
    const typed = thread({ id: 'typed', tasks: [task({ instruction: 'cut it' })] });
    const runs = quickRuns([thread({ id: 'a' }), typed, thread({ id: 'b' })], 5);
    expect(runs.map((r) => [r.thread.id, r.action.id])).toEqual([
      ['a', 'beat-cut'],
      ['b', 'beat-cut'],
    ]);
    expect(quickRuns([thread({ id: 'a' }), thread({ id: 'b' })], 1)).toHaveLength(1);
  });

  it('reads the words the editor sent when the engine expanded the instruction', () => {
    const expanded = task({ instruction: 'history...', context: { message: sent } });
    expect(quickRuns([thread({ tasks: [expanded] })], 5)).toHaveLength(1);
  });
});

describe('runState', () => {
  it.each([
    [{ status: 'working' }, 'Working', true],
    [{ status: 'needs_you', needs: 'question' }, 'Waiting for you', true],
    [{ status: 'needs_you', needs: 'decision' }, 'Needs review', false],
    [{ status: 'needs_you', needs: 'task_failed' }, 'Failed', false],
    [{ status: 'done' }, 'Done', false],
    [{ status: 'closed' }, 'Closed', false],
  ] as const)('%o reads %s', (over, label, busy) => {
    const state = runState(thread(over as Partial<Thread>));
    expect(state.label).toBe(label);
    expect(state.busy).toBe(busy);
  });
});

describe('mixTasks', () => {
  it("finds the runs a request started on other mixes, by the request's root", () => {
    const retried = task({ id: 't2', resumeRootId: 't1' });
    const run = thread({ tasks: [retried] });
    const spawned = task({ id: 's1', context: { spawnedFromTaskId: 't1', branch: 'Short' } });
    const other = task({ id: 's2', context: { spawnedFromTaskId: 'zz', branch: 'Other' } });
    expect(mixTasks(run, [retried, spawned, other]).map((t) => t.id)).toEqual(['s1']);
  });
});
