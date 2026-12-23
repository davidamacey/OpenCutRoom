// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import GenerateForm from './GenerateForm.svelte';

const fake = vi.hoisted(() => ({ genModels: vi.fn() }));
vi.mock('#lib/gen/api.js', () => fake);
vi.mock('#lib/editor/session.svelte.js', () => ({
  editorSession: () => ({ project: undefined, timeline: null, selectedClipIds: [], playhead: 0 }),
}));

const off = (configured: boolean, reason: string) => ({
  available: false,
  configured,
  reason,
  items: [],
  next_cursor: null,
  chat_model: null,
});

async function open() {
  const el = mountUi(GenerateForm as never, { queue: { submit: vi.fn() } });
  await vi.waitFor(() =>
    expect(el.querySelector('a[href="/settings"], [role="alert"]')).not.toBeNull()
  );
  return el;
}

const retry = (el: Element) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Retry');

describe('generation that cannot be used', () => {
  it('asks for a server with a link to Settings, not as a failure', async () => {
    fake.genModels.mockResolvedValue(off(false, 'Add Hearth in Settings.'));
    const el = await open();
    expect(el.querySelector('[role="alert"]')).toBeNull();
    expect(retry(el)).toBeUndefined();
    expect(el.textContent).toContain('Add Hearth in Settings.');
    expect(el.querySelector('a[href="/settings"]')).not.toBeNull();
  });

  it('reports a set-up server that fails, with Retry and the way to Settings', async () => {
    fake.genModels.mockResolvedValue(off(true, 'Hearth did not answer.'));
    const el = await open();
    expect(el.querySelector('[role="alert"]')!.textContent).toContain('Hearth did not answer.');
    expect(retry(el)).toBeDefined();
    expect(el.querySelector('a[href="/settings"]')).not.toBeNull();
  });
});
