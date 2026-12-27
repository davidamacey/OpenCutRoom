// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import GenModels from './GenModels.svelte';

afterEach(() => vi.unstubAllGlobals());

async function listed(answer: { reason: string | null; items: object[] }) {
  const body = {
    available: answer.reason === null,
    configured: true,
    next_cursor: null,
    chat_model: null,
    ...answer,
  };
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof fetch>(async () => new Response(JSON.stringify(body)))
  );
  const el = mountUi(GenModels as never);
  await vi.waitFor(() => expect(el.textContent).not.toContain('Loading'));
  return el.textContent;
}

describe('the generation models in Settings', () => {
  it('says why there are none when the generation server fails', async () => {
    const text = await listed({ reason: 'Hearth did not answer.', items: [] });
    expect(text).toContain('Hearth did not answer.');
    expect(text).not.toContain('No image, video or sound models.');
  });

  it('says there are none when a working server lists none', async () => {
    expect(await listed({ reason: null, items: [] })).toContain('No image, video or sound models.');
  });

  it('lists each model, with why one cannot run', async () => {
    const off = { id: 'ltx', name: 'LTX', kind: 'video', available: false, reason: 'No GPU.' };
    const text = await listed({ reason: null, items: [off] });
    expect(text).toContain('LTX');
    expect(text).toContain('video, No GPU.');
  });

  it('shows the licence of each model', async () => {
    const licence = { id: 'LTX-2.x Community Licence', url: null, home_use_only: false };
    const ltx = { id: 'ltx', name: 'LTX', kind: 'video', available: true, state: 'ready', licence };
    const own = { id: 'own', name: 'Own', kind: 'image', available: true, state: 'ready' };
    const text = await listed({ reason: null, items: [ltx, own] });
    expect(text).toContain('LTX-2.x Community Licence');
    expect(text).toContain('Licence: not stated');
  });
});
