// @vitest-environment jsdom
import { flushSync } from 'svelte';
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

describe('the licence of the chosen model', () => {
  const model = (id: string, extra: object = {}) => ({
    id,
    name: id,
    kind: 'video',
    capabilities: ['t2v'],
    available: true,
    sizes: ['960x544'],
    default_size: '960x544',
    default_seconds: 5,
    max_seconds: 10,
    ...extra,
  });
  const form = async (item: object) => {
    fake.genModels.mockResolvedValue({ ...off(true, ''), available: true, items: [item] });
    const el = mountUi(GenerateForm as never, { queue: { submit: vi.fn() } });
    await vi.waitFor(() => expect(el.querySelector('form')).not.toBeNull());
    return el;
  };

  it('is shown for a video model, with a warning when it is for home use only', async () => {
    const licence = { id: 'FLUX Non-Commercial', url: null, home_use_only: true };
    const text = (await form(model('flux', { licence }))).textContent;
    expect(text).toContain('FLUX Non-Commercial');
    expect(text).toContain('home use only');
    // One wording for sounds, pictures and video.
    expect(text).not.toContain('this sound');
  });

  it('is said to be missing when the server does not state it', async () => {
    expect((await form(model('own'))).textContent).toContain('Licence: not stated');
  });

  it('comes with a note that the result is AI-generated', async () => {
    const el = await form(model('own'));
    expect(el.textContent).toContain('AI-generated');
    expect(el.querySelector('a[href="/settings#ai-model-licences"]')).not.toBeNull();
  });
});

describe('generation in a new project', () => {
  it('makes a picture before the project has a timeline', async () => {
    const picture = {
      id: 'flux',
      name: 'FLUX',
      kind: 'image',
      capabilities: ['image'],
      available: true,
      sizes: ['1024x1024'],
      default_size: '1024x1024',
      default_seconds: null,
      max_seconds: null,
    };
    fake.genModels.mockResolvedValue({ ...off(true, ''), available: true, items: [picture] });
    const submit = vi.fn();
    const el = mountUi(GenerateForm as never, { queue: { submit } });
    await vi.waitFor(() => expect(el.querySelector('form')).not.toBeNull());
    [...el.querySelectorAll('button, [role="radio"]')]
      .find((b) => b.textContent?.trim() === 'Picture')!
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    flushSync();
    const prompt = el.querySelector('textarea')!;
    prompt.value = 'A red bicycle';
    prompt.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    const generate = el.querySelector<HTMLButtonElement>('button[type="submit"]')!;
    expect(generate.disabled).toBe(false);
    generate.click();
    await vi.waitFor(() => expect(submit).toHaveBeenCalled());
  });
});
