// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import ProviderCard from './ProviderCard.svelte';
import type { AssistantView } from './api.js';
import { PROVIDER_CARDS } from './forms.js';

const view: AssistantView = {
  claude: {
    installed: true,
    version: null,
    signed_in: true,
    signed_in_with: 'subscription',
    plan: null,
    uses: 'subscription',
    token_set: false,
    login: null,
  },
  anthropic: { key_set: false },
  openrouter: { key_set: true, enabled: true },
  local: { url: null, model: null, inputs: ['text'], enabled: false },
  ollama: { url: null, enabled: false },
  custom: { url: null, key_set: false, enabled: false },
  clis: [],
  default_model: { choice: null, reason: 'none', owner_choice: null, local: false, options: [] },
  desktop: false,
};

const spec = (id: string) => PROVIDER_CARDS.find((card) => card.id === id)!;

function type(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

afterEach(() => vi.unstubAllGlobals());

describe('provider card', () => {
  it('sends a typed key once, never shows the saved one, then tests the provider', async () => {
    const fetched = vi.fn(async () => new Response(JSON.stringify(view)));
    vi.stubGlobal('fetch', fetched);
    const onchange = vi.fn();
    const ontest = vi.fn();
    const el = mountUi(ProviderCard, {
      spec: spec('openrouter'),
      view,
      check: undefined,
      testing: false,
      onchange,
      ontest,
    });
    const key = el.querySelector<HTMLInputElement>('input[type="password"]')!;
    expect(key.value).toBe('');
    expect(key.placeholder).toMatch(/Saved/);
    const submit = el.querySelector<HTMLButtonElement>('button[type="submit"]')!;
    expect(submit.disabled).toBe(true);
    type(key, 'sk-or-new');
    expect(submit.disabled).toBe(false);
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(onchange).toHaveBeenCalledWith(view));
    const [url, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toMatch(/\/assistant$/);
    expect(init.method).toBe('PATCH');
    expect(JSON.parse(String(init.body))).toEqual({ openrouter: { key: 'sk-or-new' } });
    expect(ontest).toHaveBeenCalled();
  });

  it('refuses an address with a password in it before sending', () => {
    vi.stubGlobal('fetch', vi.fn());
    const el = mountUi(ProviderCard, {
      spec: spec('local'),
      view,
      check: undefined,
      testing: false,
      onchange: vi.fn(),
      ontest: vi.fn(),
    });
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://me:pw@gpu:8000');
    expect(el.querySelector<HTMLButtonElement>('button[type="submit"]')!.disabled).toBe(true);
    expect(el.textContent).toMatch(/its own field/);
  });
});
