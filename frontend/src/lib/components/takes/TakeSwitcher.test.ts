// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { WorkspaceEditItem } from '@scarlet/shared';
import { item } from '#lib/review/itemFixture.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { mountUi } from '#lib/test/mountUi.js';
import TakeSwitcher from './TakeSwitcher.svelte';

const fake = vi.hoisted(() => ({
  session: { projectId: 'p1', playhead: 0, panel: 'clip', timeline: null },
  review: { items: [] as unknown[], refresh: () => Promise.resolve() },
  used: [] as string[],
}));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => fake.session }));
vi.mock('#lib/review/review.svelte.js', () => ({ reviewState: () => fake.review }));
vi.mock('#lib/gen/api.js', () => ({
  listTakes: async () => ({
    items: [
      {
        id: 't2',
        media_id: 'm2',
        provider: 'hearth',
        model: 'ltx',
        prompt: 'a dog',
        chosen: false,
      },
      { id: 't1', media_id: 'm1', provider: 'original', model: null, prompt: '', chosen: true },
    ],
    next_cursor: null,
  }),
  useTake: async (_: string, take: string) => {
    fake.used.push(take);
    return { take: {}, change_id: 'ch1' };
  },
}));

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 10));
  flushSync();
};
const buttons = (el: HTMLElement) =>
  [...el.querySelectorAll('button')].map((b) => b.textContent?.trim());
const press = (el: HTMLElement, label: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!.click();

beforeEach(() => {
  fake.session.panel = 'clip';
  fake.review.items = [];
  fake.used.length = 0;
  toast.items = [];
});

describe('TakeSwitcher', () => {
  it('shows a take whose change waits as waiting, and leads to the review', async () => {
    const waiting: WorkspaceEditItem = item({ itemType: 'pending_change', changeId: 'ch1' });
    fake.review.refresh = async () => void (fake.review.items = [waiting]);
    const el = mountUi(TakeSwitcher as never, { clipId: 'c1' });
    await settle();
    press(el, 'Use');
    await settle();
    expect(fake.used).toEqual(['t2']);
    // The cut still shows the original, and a second press would propose the same change again.
    expect(el.textContent).toContain('In use');
    expect(buttons(el)).not.toContain('Use');
    expect(toast.items.at(-1)?.text).toBe(
      'The take waits in Review. Keep it to put it in the cut.'
    );
    press(el, 'Waits in Review');
    expect(fake.session.panel).toBe('review');

    fake.session.panel = 'clip';
    toast.items.at(-1)!.action!.run();
    expect(fake.session.panel).toBe('review');
  });

  it('offers the take again once its change was decided', async () => {
    fake.review.refresh = async () => {};
    const el = mountUi(TakeSwitcher as never, { clipId: 'c1' });
    await settle();
    press(el, 'Use');
    await settle();
    expect(buttons(el)).toContain('Use');
  });
});
