// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { toast } from '#lib/stores/toast.svelte.js';
import MixesBar from './MixesBar.svelte';

const fake = vi.hoisted(() => ({
  listeners: new Set<(event: { type: string; projectId?: string }) => void>(),
  session: null as unknown as Record<string, unknown>,
  engine: { branches: vi.fn(), switchBranch: vi.fn() },
}));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => fake.session }));
vi.mock('#lib/engine/client.js', () => ({
  engine: fake.engine,
  engineError: (e: Error) => e.message,
}));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: {
    on: (listener: (event: { type: string; projectId?: string }) => void) => {
      fake.listeners.add(listener);
      return () => fake.listeners.delete(listener);
    },
  },
}));

beforeEach(() => {
  fake.engine.branches.mockReset().mockResolvedValue({
    branches: [
      { name: 'main', head: 'v1', settings: { aspect: '16:9' }, duration: 65 },
      { name: '9:16', head: 'v2', settings: { aspect: '9:16' } },
    ],
  });
  fake.engine.switchBranch.mockReset().mockResolvedValue({ project: {} });
  fake.session = {
    projectId: 'p1',
    project: { id: 'p1', head: 'v1', branch: 'main', settings: { aspect: '16:9' } },
    selectedClipIds: ['a'],
    range: { start: 0, end: 1 },
    refresh: vi.fn().mockResolvedValue(undefined),
  };
});

const buttons = (el: HTMLElement) => [...el.querySelectorAll('button')];
const named = (el: HTMLElement, text: string) =>
  buttons(el).find((b) => b.textContent?.replace(/\s+/g, ' ').trim().startsWith(text))!;

async function open() {
  const el = mountUi(MixesBar as never);
  await vi.waitFor(() => expect(named(el, '9:16')).toBeDefined());
  return el;
}

describe('MixesBar', () => {
  it('lists the mixes, marking the open one', async () => {
    const el = await open();
    expect(named(el, 'Main').getAttribute('aria-pressed')).toBe('true');
    expect(named(el, 'Main').textContent).toContain('1:05');
    expect(named(el, '9:16').getAttribute('aria-pressed')).toBe('false');
  });

  it('switches mix and drops the selection that belonged to the other one', async () => {
    const el = await open();
    named(el, '9:16').click();
    await vi.waitFor(() => expect(fake.session.refresh).toHaveBeenCalled());
    expect(fake.engine.switchBranch).toHaveBeenCalledWith('p1', '9:16', 'v1', 'main');
    expect(fake.session.selectedClipIds).toEqual([]);
    expect(fake.session.range).toBeNull();
  });

  it('makes a square mix from the main cut', async () => {
    const el = await open();
    named(el, 'New mix').click();
    flushSync();
    named(el, '1:1 mix').click();
    await vi.waitFor(() => expect(fake.engine.switchBranch).toHaveBeenCalled());
    expect(fake.engine.switchBranch).toHaveBeenCalledWith('p1', '1:1', 'v1', 'main', 'v1', {
      aspect: '1:1',
    });
    await vi.waitFor(() =>
      expect(toast.success).toHaveBeenCalledWith(
        'Made the 1:1 mix from the main cut and opened it.'
      )
    );
  });

  it('shows why the mixes could not be read', async () => {
    fake.engine.branches.mockRejectedValue(new Error('Engine down.'));
    const el = mountUi(MixesBar as never);
    await vi.waitFor(() =>
      expect(el.querySelector('[role="alert"]')?.textContent).toBe('Engine down.')
    );
  });

  it('reads the mixes again after the socket reconnects', async () => {
    await open();
    expect(fake.engine.branches).toHaveBeenCalledTimes(1);
    for (const listener of fake.listeners)
      listener({ type: 'project.subscribed', projectId: 'p1' });
    await vi.waitFor(() => expect(fake.engine.branches).toHaveBeenCalledTimes(2));
  });
});
