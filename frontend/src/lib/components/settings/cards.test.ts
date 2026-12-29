// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import CuesCard from './CuesCard.svelte';
import FoldersCard from './FoldersCard.svelte';
import MasksCard from './MasksCard.svelte';
import SuiteCard from './SuiteCard.svelte';
import type { ServiceStatus, Settings } from './api.js';
import { SUITE_SERVICES } from './forms.js';

const settings: Settings = {
  openprocessor_url: null,
  openprocessor_key_set: false,
  openprocessor_write_key_set: false,
  hearth_url: 'http://hearth:8000',
  hearth_key_set: true,
  transcribe_url: null,
  transcribe_key_set: false,
  transcribe_model: 'whisper-1',
  transcribe_client: null,
  transcribe_client_secret_set: false,
  openspeakers_key_set: false,
  fcp_path_from: null,
  fcp_path_to: null,
  films_dir: '/data/films',
  transcribe_backend_url: null,
  transcribe_backend_token_set: false,
  cues_enabled: false,
  cues_emotion: false,
};

const found = (over: Partial<ServiceStatus>): ServiceStatus => ({
  configured: true,
  state: 'ready',
  state_label: 'Ready',
  message: 'Ready.',
  reached: true,
  scopes: [],
  abilities: [],
  models: [],
  ...over,
});

const card = (id: string, status: ServiceStatus | undefined) =>
  mountUi(SuiteCard, {
    ...SUITE_SERVICES.find((s) => s.id === id)!,
    settings,
    status,
    onsaved: vi.fn(),
  });

function type(input: HTMLInputElement, value: string) {
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

const submit = (el: Element) => el.querySelector<HTMLButtonElement>('button[type="submit"]')!;

afterEach(() => vi.unstubAllGlobals());

describe('settings cards', () => {
  it('saves only the changed address and then shows the saved settings', async () => {
    const saved = { ...settings, hearth_url: 'http://other:8000' };
    const fetched = vi.fn(async () => new Response(JSON.stringify(saved)));
    vi.stubGlobal('fetch', fetched);
    const onsaved = vi.fn();
    const el = mountUi(SuiteCard, {
      id: 'hearth',
      name: 'Hearth',
      unlocks: 'Generation',
      settings,
      status: undefined,
      onsaved,
    });
    expect(submit(el).disabled).toBe(true);
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://other:8000');
    expect(submit(el).disabled).toBe(false);
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(onsaved).toHaveBeenCalledWith(saved));
    const [, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
    expect(init.method).toBe('PATCH');
    expect(JSON.parse(String(init.body))).toEqual({ hearth_url: 'http://other:8000' });
  });

  it('tests the address as typed, before saving it, and says what was found', async () => {
    const fetched = vi.fn(
      async () => new Response(JSON.stringify(found({ state: 'off', message: 'It wants a key.' })))
    );
    vi.stubGlobal('fetch', fetched);
    const el = mountUi(SuiteCard, {
      id: 'openprocessor',
      name: 'OpenProcessor',
      unlocks: 'Library',
      settings,
      status: undefined,
      onsaved: vi.fn(),
    });
    const test = [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Test')!;
    expect(test.disabled).toBe(true);
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://op:8000');
    expect(el.querySelector<HTMLInputElement>('input[type="password"]')!.placeholder).toBe(
      'Paste a key'
    );
    test.click();
    await vi.waitFor(() => expect(el.textContent).toContain('It wants a key.'));
    const [url, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toMatch(/\/settings\/check$/);
    expect(JSON.parse(String(init.body))).toEqual({
      service: 'openprocessor',
      url: 'http://op:8000',
    });
  });

  it('has an OpenSpeakers card, which saves its address and key', async () => {
    const service = SUITE_SERVICES.find((s) => s.name === 'OpenSpeakers');
    expect(service?.id).toBe('openspeakers');
    const fetched = vi.fn(async () => new Response(JSON.stringify(settings)));
    vi.stubGlobal('fetch', fetched);
    const onsaved = vi.fn();
    const el = mountUi(SuiteCard, { ...service!, settings, status: undefined, onsaved });
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://speakers:8080');
    type(el.querySelector<HTMLInputElement>('input[type="password"]')!, 'sk');
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(onsaved).toHaveBeenCalled());
    const [, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
    expect(init.method).toBe('PATCH');
    expect(JSON.parse(String(init.body))).toEqual({
      openspeakers_url: 'http://speakers:8080',
      openspeakers_key: 'sk',
    });
  });

  it('says a saved key is removed with a new address, until the key is typed again', () => {
    const el = mountUi(SuiteCard, {
      id: 'hearth',
      name: 'Hearth',
      unlocks: 'Generation',
      settings,
      status: undefined,
      onsaved: vi.fn(),
    });
    const url = el.querySelector<HTMLInputElement>('input[type="url"]')!;
    const warned = () => el.textContent!.includes('removes the saved key');
    expect(warned()).toBe(false);
    type(url, 'http://hearth:8000/');
    expect(warned()).toBe(false);
    type(url, 'http://other:8000');
    expect(warned()).toBe(true);
    type(el.querySelector<HTMLInputElement>('input[type="password"]')!, 'k2');
    expect(warned()).toBe(false);
  });

  it.each([
    ['ready', 'Ready', 'Ready.'],
    [
      'partly',
      'Partly ready',
      'Partly ready. The gateway has no video model ready. Add one there.',
    ],
    ['off', 'Off', 'Nothing answers at that address. Start the service, or correct the address.'],
  ] as const)('shows a %s service with its sentence', (state, label, message) => {
    const el = card('hearth', found({ state, state_label: label, message }));
    expect(el.querySelector('.chip')?.textContent?.trim()).toBe(label);
    expect(el.textContent).toContain(message);
  });

  it('lists each ability with why it is missing, the shared folder and the models', () => {
    const el = card(
      'transcribe',
      found({
        state: 'partly',
        message: 'Partly ready.',
        version: '0.8.0',
        models: ['diar'],
        abilities: [
          { name: 'words', label: 'Words', ready: true },
          {
            name: 'separate',
            label: 'Voice and music separation',
            ready: false,
            reason: 'Its model is not installed.',
          },
        ],
        shared_folder: {
          writable_here: true,
          readable_there: false,
          message: 'Check the paths.',
        },
      })
    );
    const lines = [...el.querySelectorAll('li')].map((li) => li.textContent?.replace(/\s+/g, ' '));
    expect(lines).toContainEqual(expect.stringContaining('Words ready'));
    expect(lines).toContainEqual(
      expect.stringContaining('Voice and music separation: Its model is not installed.')
    );
    expect(el.textContent).toContain('Check the paths.');
    expect(el.textContent).toContain('0.8.0');
    expect(el.textContent).toContain('diar');
  });

  it('saves a write key for the library on its own, and says it goes with the address', async () => {
    const fetched = vi.fn(async () => new Response(JSON.stringify(settings)));
    vi.stubGlobal('fetch', fetched);
    const onsaved = vi.fn();
    const el = mountUi(SuiteCard, {
      ...SUITE_SERVICES.find((s) => s.id === 'openprocessor')!,
      settings: {
        ...settings,
        openprocessor_url: 'http://op:8000',
        openprocessor_write_key_set: true,
      },
      status: undefined,
      onsaved,
    });
    const [key, writeKey] = [...el.querySelectorAll<HTMLInputElement>('input[type="password"]')];
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://other:8000');
    expect(el.textContent).toContain('removes the saved key');
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://op:8000');
    type(writeKey!, 'op_write');
    expect(key!.value).toBe('');
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(onsaved).toHaveBeenCalled());
    const [, init] = fetched.mock.calls[0] as unknown as [string, RequestInit];
    expect(JSON.parse(String(init.body))).toEqual({ openprocessor_write_key: 'op_write' });
  });

  it('says under the films folder why Save is off', () => {
    const el = mountUi(FoldersCard, { settings, onsaved: vi.fn() });
    const films = el.querySelector<HTMLInputElement>('input')!;
    type(films, 'films');
    expect(submit(el).disabled).toBe(true);
    expect(films.getAttribute('aria-invalid')).toBe('true');
    const reason = films.getAttribute('aria-describedby')!.split(' ')[0];
    expect(el.querySelector(`[id="${reason}"]`)?.textContent).toContain('full path');
  });

  it('enables saving the folders once one is changed', () => {
    const el = mountUi(FoldersCard, { settings, onsaved: vi.fn() });
    expect(submit(el).disabled).toBe(true);
    type(el.querySelector<HTMLInputElement>('input')!, '/data/other');
    expect(submit(el).disabled).toBe(false);
  });
});

describe('CuesCard', () => {
  it('says a saved token is removed with a new address, until the token is typed again', () => {
    const saved = {
      ...settings,
      transcribe_backend_url: 'http://ot:8080',
      transcribe_backend_token_set: true,
    };
    const el = mountUi(CuesCard, { settings: saved, onsaved: vi.fn() });
    const warned = () => el.textContent!.includes('removes the saved token');
    expect(warned()).toBe(false);
    // The address field is the second input, after the switch.
    type(el.querySelectorAll<HTMLInputElement>('input')[1]!, 'http://other:8080');
    expect(warned()).toBe(true);
    type(el.querySelector<HTMLInputElement>('input[type="password"]')!, 'otst_2');
    expect(warned()).toBe(false);
  });

  it('starts off, and saving turns cues on without touching the token', () => {
    const el = mountUi(CuesCard, { settings, onsaved: vi.fn() });
    const [enabled, , , emotion] = [...el.querySelectorAll<HTMLInputElement>('input')];
    expect(enabled!.checked).toBe(false);
    expect(emotion!.checked).toBe(false);
    expect(submit(el).disabled).toBe(true);
    enabled!.click();
    flushSync();
    expect(submit(el).disabled).toBe(false);
  });

  it('refuses an address that is not http', () => {
    const el = mountUi(CuesCard, { settings, onsaved: vi.fn() });
    const url = el.querySelectorAll<HTMLInputElement>('input')[1]!;
    type(url, 'ftp://ot');
    expect(url.getAttribute('aria-invalid')).toBe('true');
    expect(submit(el).disabled).toBe(true);
  });
});

describe('the AI masks card', () => {
  const reason = 'AI masks are off: no mask service is set up. Add its address in Settings.';
  const masks = (status: () => object, over: Partial<Settings> = {}) => {
    const sent: unknown[] = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(async (path: string, init?: RequestInit) => {
        if (path.endsWith('/masks')) return new Response(JSON.stringify(status()));
        sent.push(JSON.parse(String(init?.body)));
        return new Response(JSON.stringify({ ...settings, masks_url: 'http://masks:9000' }));
      })
    );
    const onsaved = vi.fn();
    const el = mountUi(MasksCard, { settings: { ...settings, ...over }, onsaved });
    return { el, sent, onsaved };
  };

  it('says why masks are off, saves an address, and then says what makes them', async () => {
    let status: object = { ready: false, reason, abilities: null };
    const { el, sent, onsaved } = masks(() => status);
    await vi.waitFor(() => expect(el.textContent).toContain(reason));
    status = { ready: true, reason: null, abilities: { model: 'sam2.1-hiera-base-plus' } };
    type(el.querySelector<HTMLInputElement>('input[type="url"]')!, 'http://masks:9000');
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(el.textContent).toContain('sam2.1-hiera-base-plus'));
    expect(sent).toEqual([{ masks_url: 'http://masks:9000' }]);
    expect(onsaved).toHaveBeenCalledOnce();
    expect(el.textContent).not.toContain(reason);
  });

  it('turns masks off with an empty address, and takes none that is not one', () => {
    const { el } = masks(() => ({ ready: true }), { masks_url: 'http://masks:9000' });
    const address = el.querySelector<HTMLInputElement>('input[type="url"]')!;
    expect(address.value).toBe('http://masks:9000');
    expect(submit(el).disabled).toBe(true);
    type(address, 'masks');
    expect(submit(el).disabled).toBe(true);
    expect(el.textContent).toContain('This is not a web address.');
    type(address, '');
    expect(submit(el).disabled).toBe(false);
  });
});
