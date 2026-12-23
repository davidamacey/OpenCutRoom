// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { WorkspaceEditItem } from '@scarlet/shared';
import { item } from '#lib/review/itemFixture.js';
import { mountUi } from '#lib/test/mountUi.js';
import { HAND_EDIT } from '#lib/timeline/handEdit.js';
import ReviewList from './ReviewList.svelte';

const fake = vi.hoisted(() => ({
  review: null as unknown as Record<string, unknown>,
  chat: null as unknown as Record<string, unknown>,
}));
vi.mock('#lib/review/review.svelte.js', () => ({ reviewState: () => fake.review }));
vi.mock('#lib/editor/shared.js', () => ({ chatStore: () => fake.chat }));
vi.mock('#lib/editor/session.svelte.js', () => ({
  editorSession: () => ({ seek: vi.fn(), sourceMediaId: null }),
}));

const change = (id: string, extra: object = {}) => ({
  id,
  author: { type: 'agent', name: 'Claude' },
  state: 'approved',
  ...extra,
});
const hand = (id: string) =>
  change(id, { author: { type: 'human', name: 'Sam' }, reason: HAND_EDIT });

const done = (label: string, changeId: string): WorkspaceEditItem =>
  item({ label, changeId, section: 'done', threadId: changeId });

beforeEach(() => {
  fake.review = {
    items: [done('Overwrite with a.mp4', 'chg_hand'), done('Cut a pause', 'chg_ai')],
    total: 2,
    loaded: true,
    error: null,
    tab: 'done',
    busy: null,
    comparison: null,
  };
  fake.chat = {
    loading: false,
    data: { tasks: [], events: {}, changes: [hand('chg_hand'), change('chg_ai')] },
  };
});

const cards = (el: Element) =>
  [...el.querySelectorAll('article h3')].map((h) => h.textContent?.trim());
const count = (el: Element) => el.querySelector('#review-tab-done')!.textContent;

describe('ReviewList', () => {
  it('has no card for an edit made by hand, so nothing offers to reject or revise it', () => {
    const el = mountUi(ReviewList as never);
    expect(cards(el)).toEqual(['Cut a pause']);
    expect(count(el)).toContain('1');
    expect(el.textContent).not.toContain('Showing');
  });

  it('holds the rows back until it can tell them apart', () => {
    fake.chat = { loading: true, data: { tasks: [], events: {}, changes: [] } };
    const el = mountUi(ReviewList as never);
    expect(cards(el)).toEqual([]);
  });

  it('shows the message that asked for the edit, not the one that opened the chat', () => {
    const first = 'Describe this project, then suggest one cut. Do not change the timeline.';
    const second = 'Remove the short pause after his opening "Hi".';
    const asked = (id: string, instruction: string) => ({
      id,
      instruction,
      context: {},
      createdBy: { type: 'human', name: 'Sam' },
    });
    fake.review.items = [
      item({
        itemType: 'staged_call',
        section: 'done',
        changeId: 'chg_ai',
        threadId: 'tsk_1',
        threadTitle: first,
        label: 'Cut a pause',
      }),
    ];
    fake.chat = {
      loading: false,
      data: {
        tasks: [asked('tsk_1', first), asked('tsk_2', second)],
        events: {},
        changes: [change('chg_ai', { taskId: 'tsk_2' })],
      },
    };
    const card = mountUi(ReviewList as never).querySelector('article')!;
    expect(card.textContent).toContain(second);
    expect(card.textContent).not.toContain('Do not change the timeline');
  });

  it('heads a waiting question with the message it is about', () => {
    fake.review.tab = 'needs_review';
    fake.review.items = [
      item({
        itemType: 'question',
        status: 'needs_answer',
        changeId: undefined,
        taskId: 'tsk_2',
        threadTitle: 'The first message',
        label: 'The first message',
        question: 'Which take?',
      }),
    ];
    fake.chat = {
      loading: false,
      data: {
        tasks: [
          {
            id: 'tsk_2',
            instruction: 'Use the better take',
            context: {},
            createdBy: { type: 'human' },
          },
        ],
        events: {},
        changes: [],
      },
    };
    const el = mountUi(ReviewList as never);
    expect(cards(el)).toEqual(['Use the better take']);
    expect(el.textContent).not.toContain('The first message');
  });
});

describe('Revise without an assistant', () => {
  const host = {
    id: 'hst_1',
    online: true,
    agents: [{ id: 'claude', installed: true, loggedIn: true, models: ['opus'] }],
  };
  const open = (hosts: object[], hostsLoaded = true) => {
    fake.review.items = [done('Cut a pause', 'chg_ai')];
    fake.chat = { ...fake.chat, hosts, hostsLoaded };
    const el = mountUi(ReviewList as never);
    const revise = [...el.querySelectorAll('button')].find(
      (b) => b.textContent?.trim() === 'Revise'
    )!;
    return { el, revise };
  };

  it('is off, says why and links to Settings', () => {
    const { el, revise } = open([]);
    expect(revise.disabled).toBe(true);
    const why = el.querySelector(`#${revise.getAttribute('aria-describedby')}`)!;
    expect(why.textContent).toContain('Revise needs an assistant');
    expect(why.querySelector('a')!.getAttribute('href')).toBe('/settings');
    expect(revise.title).toContain('Settings');
  });

  it('is on when a model is set up, and while that is still being read', () => {
    for (const { el, revise } of [open([host]), open([], false)]) {
      expect(revise.disabled).toBe(false);
      expect(el.querySelector('a[href="/settings"]')).toBeNull();
    }
  });
});
