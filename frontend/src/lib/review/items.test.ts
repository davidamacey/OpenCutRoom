import type { Task, WorkspaceEditItem } from '@scarlet/shared';
import { describe, expect, it } from 'vitest';
import {
  actionsFor,
  groupItems,
  itemKey,
  outcomeMessage,
  requestOf,
  shownStatus,
} from './items.js';
import { item } from './itemFixture.js';

describe('groupItems', () => {
  it('splits by section in timeline order, with whole-video questions first', () => {
    const grouped = groupItems([
      item({ label: 'late', at: 30 }),
      item({ label: 'early', at: 3 }),
      item({ label: 'question', itemType: 'question', at: undefined }),
      item({ label: 'done', section: 'done', at: 5 }),
      item({ label: 'old safe', section: 'safe_edits', at: 1 }),
    ]);
    expect(grouped.needs_review.map((i) => i.label)).toEqual(['question', 'early', 'late']);
    expect(grouped.done.map((i) => i.label)).toEqual(['old safe', 'done']);
    expect(grouped.working).toEqual([]);
  });

  it("keeps the engine's order for work in progress", () => {
    const grouped = groupItems([
      item({ label: 'running', section: 'working', at: 40 }),
      item({ label: 'queued', section: 'working', at: 2 }),
    ]);
    expect(grouped.working.map((i) => i.label)).toEqual(['running', 'queued']);
  });
});

describe('itemKey', () => {
  it('tells apart the edits of one change and the calls of one pass', () => {
    const keys = [
      itemKey(item({ spot: 0 })),
      itemKey(item({ spot: 1 })),
      itemKey(item({ itemType: 'staged_call', spot: undefined, cutIndex: 0 })),
      itemKey(item({ itemType: 'question', changeId: undefined, spot: undefined, taskId: 't' })),
    ];
    expect(new Set(keys).size).toBe(4);
  });
});

describe('actionsFor', () => {
  it('offers keep, revise, reject and the comparison on an applied edit', () => {
    expect(actionsFor(item({ status: 'flagged' }))).toEqual({
      keep: 'Keep',
      reject: 'Reject',
      revise: true,
      unkeep: false,
      choose: false,
      answer: false,
      compare: true,
    });
  });

  it('calls keeping a to-do "Done" and plays nothing for it', () => {
    const actions = actionsFor(item({ itemType: 'todo_marker', status: 'todo' }));
    expect(actions.keep).toBe('Done');
    expect(actions.compare).toBe(false);
  });

  it('takes back a keep only where the engine says so', () => {
    expect(actionsFor(item({ status: 'kept', canUnkeep: true })).unkeep).toBe(true);
    expect(actionsFor(item({ status: 'kept' })).unkeep).toBe(false);
    expect(actionsFor(item({ status: 'kept' })).keep).toBeUndefined();
  });

  it('asks for a choice on an open call and an answer on a question', () => {
    expect(actionsFor(item({ itemType: 'staged_call', status: 'call_open' })).choose).toBe(true);
    const question = actionsFor(
      item({ itemType: 'question', status: 'needs_answer', changeId: undefined, range: undefined })
    );
    expect(question).toMatchObject({ answer: true, compare: false, revise: false });
  });

  it.each(['rejected', 'revising', 'queued', 'up_next', 'rejecting', 'adding'])(
    'offers no decision while %s',
    (status) => {
      const actions = actionsFor(item({ status }));
      expect(actions.keep).toBeUndefined();
      expect(actions.reject).toBeUndefined();
      expect(actions.revise).toBe(false);
    }
  );
});

describe('shownStatus', () => {
  it('shows an applied change the editor kept as kept, with Keep gone and Undo keep offered', () => {
    // What the engine sends after a Keep on an ordinary change: still `applied`, now with `canUnkeep`.
    const kept = item({ status: 'applied', canUnkeep: true });
    expect(shownStatus(kept)).toBe('kept');
    expect(actionsFor(kept).keep).toBeUndefined();
    expect(actionsFor(kept).unkeep).toBe(true);
    expect(actionsFor(item({ status: 'applied' })).keep).toBe('Keep');
  });
});

describe('outcomeMessage', () => {
  it("says what became of a kept change, with the engine's reason", () => {
    expect(outcomeMessage('applied')).toBe('Kept.');
    expect(outcomeMessage('sent_back', 'A newer edit moved it.')).toBe(
      'It overlaps a newer edit, so the assistant is redoing it. A newer edit moved it.'
    );
    expect(outcomeMessage('something_new')).toBe('Saved.');
  });
});

describe('requestOf', () => {
  it("quotes the person's message, and nobody for the second pass the engine queued for them", () => {
    const row = { taskId: 'tsk_1' } as WorkspaceEditItem;
    const asked = (context: Partial<Task['context']>) => {
      const task = { id: 'tsk_1', instruction: 'Cut it', createdBy: { type: 'human' }, context };
      return requestOf(row, { tasks: [task as Task], changes: [] });
    };
    expect(asked({})).toBe('Cut it');
    expect(asked({ finalReview: true, message: 'Final check' })).toBeUndefined();
  });
});
