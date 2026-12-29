// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import MixesBar from './MixesBar.svelte';

interface Event {
  type: string;
  projectId?: string;
  branches?: unknown[];
}
const fake = vi.hoisted(() => ({
  listeners: new Set<(event: Event) => void>(),
  session: null as unknown as Record<string, unknown>,
  controller: null as unknown,
  engine: { branches: vi.fn(), switchBranch: vi.fn(), proposeChangeSummary: vi.fn() },
}));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => fake.controller }));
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
    on: (listener: (event: Event) => void) => {
      fake.listeners.add(listener);
      return () => fake.listeners.delete(listener);
    },
  },
}));

beforeEach(() => {
  fake.engine.branches.mockReset().mockResolvedValue({
    branches: [
      { name: 'main', head: 'v1', settings: { aspect: '16:9' }, duration: 65 },
      { name: '9:16', head: 'v2', settings: { aspect: '9:16' }, duration: 20 },
    ],
  });
  fake.engine.switchBranch.mockReset().mockResolvedValue({ project: {} });
  fake.session = {
    projectId: 'p1',
    project: { id: 'p1', head: 'v1', branch: 'main', settings: { aspect: '16:9' } },
    selectedClipIds: ['a'],
    range: { start: 0, end: 1 },
    timeline: { ...timeline([track('v1', 'video', [media('a', 0, 0, 65)])]), version: 'v1' },
    refresh: vi.fn().mockResolvedValue(undefined),
    catchUp: vi.fn().mockResolvedValue(undefined),
  };
  fake.controller = new TimelineController(withPlace(fake.session) as never, fake.engine as never);
});

const emit = (event: Event) => {
  for (const listener of fake.listeners) listener({ projectId: 'p1', ...event });
  flushSync();
};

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

  it('switches after the edits before it, on the head they left', async () => {
    const el = await open();
    let answer = (_: unknown) => {};
    fake.engine.proposeChangeSummary.mockReturnValue(new Promise((r) => (answer = r)));
    fake.session.catchUp = vi.fn(async () => {
      fake.session.project = { ...(fake.session.project as object), head: 'v3' };
    });
    const saving = (fake.controller as TimelineController).commit(
      [{ op: 'removeClip', clipId: 'a' }],
      'Delete clips'
    );
    named(el, '9:16').click();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(fake.engine.switchBranch).not.toHaveBeenCalled();
    answer({ change: { id: 'c', toVersion: 'v3' } });
    await saving;
    await vi.waitFor(() =>
      expect(fake.engine.switchBranch).toHaveBeenCalledWith('p1', '9:16', 'v3', 'main')
    );
  });

  it('keeps the selection when the switch is refused, and says why', async () => {
    fake.engine.switchBranch.mockRejectedValue(new Error('The edit changed.'));
    const el = await open();
    named(el, '9:16').click();
    await vi.waitFor(() => expect(toast.error).toHaveBeenCalledWith('The edit changed.'));
    await vi.waitFor(() => expect(named(el, '9:16').disabled).toBe(false));
    expect(fake.session.selectedClipIds).toEqual(['a']);
  });

  it('reads nothing after a save on the open mix, whose length is on screen already', async () => {
    const el = await open();
    emit({ type: 'project.updated' });
    emit({
      type: 'branches.updated',
      branches: [
        { name: 'main', head: 'v3', settings: { aspect: '16:9' } },
        { name: '9:16', head: 'v2', settings: { aspect: '9:16' } },
      ],
    });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(fake.engine.branches).toHaveBeenCalledTimes(1);
    expect(named(el, 'Main').textContent).toContain('1:05');
    expect(named(el, '9:16').textContent).toContain('0:20');
  });

  it('reads the mixes again when another one was edited', async () => {
    await open();
    emit({
      type: 'branches.updated',
      branches: [
        { name: 'main', head: 'v1', settings: { aspect: '16:9' } },
        { name: '9:16', head: 'v4', settings: { aspect: '9:16' } },
      ],
    });
    await vi.waitFor(() => expect(fake.engine.branches).toHaveBeenCalledTimes(2));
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
