// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import ClaudeCard from './ClaudeCard.svelte';
import DefaultModelCard from './DefaultModelCard.svelte';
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
    haiku_compaction: 'default',
    login: null,
  },
  anthropic: { key_set: false, from_env: false },
  openrouter: { key_set: true, enabled: true },
  local: { url: null, model: null, inputs: ['text'], enabled: false, models: {} },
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

describe('default model card', () => {
  it('shows a saved choice whose model no test has listed yet', () => {
    const choice = { agent: 'claude' as const, model: 'claude-haiku-5-5' };
    const el = mountUi(DefaultModelCard, {
      view: {
        ...view,
        default_model: {
          choice,
          reason: 'owner',
          owner_choice: choice,
          local: false,
          options: [{ agent: 'claude', model: null, local: false }],
        },
      } as AssistantView,
      checks: {},
      syncError: '',
      onchange: vi.fn(),
    });
    flushSync();
    expect(el.querySelector('select')!.value).toBe('claude:claude-haiku-5-5');
  });
});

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

  it('says a saved key is removed with a new address, until the key is typed again', () => {
    const el = mountUi(ProviderCard, {
      spec: spec('custom'),
      view: { ...view, custom: { url: 'https://a.example', key_set: true, enabled: true } },
      check: undefined,
      testing: false,
      onchange: vi.fn(),
      ontest: vi.fn(),
    });
    const url = el.querySelector<HTMLInputElement>('input[type="url"]')!;
    const warned = () => el.textContent!.includes('removes the saved key');
    expect(warned()).toBe(false);
    type(url, 'https://b.example');
    expect(warned()).toBe(true);
    type(el.querySelector<HTMLInputElement>('input[type="password"]')!, 'k2');
    expect(warned()).toBe(false);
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

const testButton = (el: Element) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Test')!;

const answer = (body: unknown, status = 200) =>
  vi.fn(async () => new Response(JSON.stringify(body), { status }));

const sent = (fetched: ReturnType<typeof answer>) => {
  const [url, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
  return { url, body: JSON.parse(String(init.body)) as unknown };
};

const card = (id: string, ontest = vi.fn()) =>
  mountUi(ProviderCard, {
    spec: spec(id),
    view,
    check: undefined,
    testing: false,
    onchange: vi.fn(),
    ontest,
  });

describe('testing what is typed, before it is saved', () => {
  it('sends the typed address and shows the answer only while it is still typed', async () => {
    const fetched = answer({
      provider: 'local',
      configured: true,
      reachable: true,
      signed_in: null,
      models: [{ id: 'glimmer', label: null, inputs: ['text'] }],
      message: null,
    });
    vi.stubGlobal('fetch', fetched);
    const el = card('local');
    const url = el.querySelector<HTMLInputElement>('input[type="url"]')!;
    expect(testButton(el).disabled).toBe(true);
    type(url, 'http://gpu:8000');
    expect(testButton(el).disabled).toBe(false);
    testButton(el).click();
    await vi.waitFor(() => expect(el.textContent).toContain('1 model: glimmer'));
    expect(sent(fetched).url).toMatch(/\/assistant\/check$/);
    expect(sent(fetched).body).toEqual({ provider: 'local', url: 'http://gpu:8000' });
    type(url, 'http://gpu:8001');
    expect(el.textContent).not.toContain('glimmer');
  });

  it('can test Ollama on this computer with the address left empty', () => {
    vi.stubGlobal('fetch', vi.fn());
    const ontest = vi.fn();
    const el = card('ollama', ontest);
    expect(testButton(el).disabled).toBe(false);
    testButton(el).click();
    expect(ontest).toHaveBeenCalled();
  });

  it('sends a typed key, and shows why the server refused', async () => {
    const fetched = answer({ error: { code: 'invalid', message: 'Type the key again.' } }, 400);
    vi.stubGlobal('fetch', fetched);
    const el = card('custom');
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'https://gateway.example.com');
    type(el.querySelector<HTMLInputElement>('input[type="password"]')!, 'typed');
    testButton(el).click();
    await vi.waitFor(() => expect(el.textContent).toContain('Type the key again.'));
    expect(sent(fetched).body).toEqual({
      provider: 'custom',
      url: 'https://gateway.example.com',
      key: 'typed',
    });
  });
});

/** The input a label names. */
const field = (el: Element, name: RegExp) => {
  const label = [...el.querySelectorAll('label')].find((l) => name.test(l.textContent ?? ''))!;
  return (label.querySelector('input') ??
    [...el.querySelectorAll('input')].find((input) => input.id === label.htmlFor))!;
};

const submitOf = (input: HTMLInputElement) =>
  input.closest('form')!.querySelector<HTMLButtonElement>('button[type="submit"]')!;

const save = (input: HTMLInputElement) =>
  input.form!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));

function tick(input: HTMLInputElement) {
  input.click();
  flushSync();
}

describe("the local model's limits", () => {
  const local = (model: string | null, listed: { id: string; context_tokens?: number }[]) =>
    mountUi(ProviderCard, {
      spec: spec('local'),
      view: { ...view, local: { ...view.local, url: 'http://gpu:8000', model, enabled: true } },
      check: {
        provider: 'local',
        configured: true,
        reachable: true,
        signed_in: null,
        models: listed.map((m) => ({ ...m, label: null, inputs: [] })),
        message: null,
      },
      testing: false,
      onchange: vi.fn(),
      ontest: vi.fn(),
    });

  it("fills in the context the server reports, and saves it as that model's", async () => {
    const fetched = answer(view);
    vi.stubGlobal('fetch', fetched);
    const el = local('glimmer', [{ id: 'glimmer', context_tokens: 32768 }]);
    const context = field(el, /Context/);
    expect(context.value).toBe('32768');
    expect(el.textContent).toContain('The server says 32768');
    save(context);
    await vi.waitFor(() => expect(fetched).toHaveBeenCalled());
    expect(sent(fetched).body).toEqual({
      local: { models: { glimmer: { context_tokens: 32768 } } },
    });
  });

  it('shows a length nobody gave as unknown', () => {
    const el = local('glimmer', [{ id: 'glimmer' }]);
    const context = field(el, /Context/);
    expect([context.value, context.placeholder]).toEqual(['', 'Unknown']);
    expect(submitOf(context).disabled).toBe(true);
  });

  it('saves compaction and sound, and refuses a size Claude Code would not take', async () => {
    const fetched = answer(view);
    vi.stubGlobal('fetch', fetched);
    const el = local(null, []);
    const compact = field(el, /Compact/);
    type(compact, '5000');
    expect(submitOf(compact).disabled).toBe(true);
    expect(el.textContent).toContain('at least 100000');
    type(compact, '100000');
    tick(field(el, /Audio/));
    save(compact);
    await vi.waitFor(() => expect(fetched).toHaveBeenCalled());
    expect(sent(fetched).body).toEqual({
      local: { compact_tokens: 100000, inputs: ['text', 'audio'] },
    });
  });
});

describe('Claude card', () => {
  it('saves when sessions are compacted, and Haiku on its own', async () => {
    const fetched = answer(view);
    vi.stubGlobal('fetch', fetched);
    const el = mountUi(ClaudeCard, {
      view,
      check: undefined,
      testing: false,
      onchange: vi.fn(),
      ontest: vi.fn(),
    });
    const compact = field(el, /Compact sessions/);
    expect(submitOf(compact).disabled).toBe(true);
    type(compact, '99999');
    expect(submitOf(compact).disabled).toBe(true);
    type(compact, '300000');
    tick(field(el, /Haiku/));
    save(compact);
    await vi.waitFor(() => expect(fetched).toHaveBeenCalled());
    expect(sent(fetched).body).toEqual({
      claude: { compact_tokens: 300000, haiku_compaction: 'price_step' },
    });
  });

  it('in the web app without Claude Code, says how to bring it and links the steps', () => {
    const el = mountUi(ClaudeCard, {
      view: { ...view, desktop: false, claude: { ...view.claude, installed: false } },
      check: undefined,
      testing: false,
      onchange: vi.fn(),
      ontest: vi.fn(),
    });
    const alert = el.querySelector('[role="alert"]')!;
    expect(alert.textContent).toContain('Mount the one on your computer');
    expect(alert.querySelector('a')!.getAttribute('href')).toContain(
      '#claude-code-in-the-docker-image'
    );
  });

  const claude = (uses: 'api_key' | 'subscription', anthropic = view.anthropic) =>
    mountUi(ClaudeCard, {
      view: { ...view, anthropic, claude: { ...view.claude, uses } },
      check: undefined,
      testing: false,
      onchange: vi.fn(),
      ontest: vi.fn(),
    });

  it('tests a typed API key before it is saved', async () => {
    const fetched = answer({
      provider: 'anthropic',
      configured: true,
      reachable: true,
      signed_in: false,
      models: [],
      message: 'The key was not accepted.',
    });
    vi.stubGlobal('fetch', fetched);
    const el = claude('api_key');
    expect(testButton(el).disabled).toBe(true);
    const key = el.querySelector<HTMLInputElement>('input[type="password"]')!;
    expect(key.placeholder).toBe('Paste a key');
    type(key, 'sk-ant-typed');
    testButton(el).click();
    await vi.waitFor(() => expect(el.textContent).toContain('The key was not accepted.'));
    expect(sent(fetched).body).toEqual({ provider: 'anthropic', key: 'sk-ant-typed' });
  });

  it("says when the key comes from the server's environment, which this page cannot remove", () => {
    const el = claude('api_key', { key_set: true, from_env: true });
    expect(el.textContent).toContain('From the server’s environment');
    expect(el.textContent).not.toContain('Remove');
    expect(testButton(el).disabled).toBe(false);
  });

  it('offers the token field with a button that looks like one', () => {
    const el = claude('subscription');
    const toggle = [...el.querySelectorAll('button')].find(
      (b) => b.textContent?.trim() === 'Use a token instead'
    )!;
    expect(toggle.classList.contains('btn-sm')).toBe(true);
    expect(toggle.classList.contains('btn-ghost')).toBe(false);
  });
});
