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

const cards = (el: Element) => [...el.querySelectorAll('article h3')].map((h) => h.textContent);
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
});
