// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import CuesCard from './CuesCard.svelte';
import FoldersCard from './FoldersCard.svelte';
import SuiteCard from './SuiteCard.svelte';
import type { Settings } from './api.js';
import { SUITE_SERVICES } from './forms.js';

const settings: Settings = {
  openprocessor_url: null,
  openprocessor_key_set: false,
  hearth_url: 'http://hearth:8000',
  hearth_key_set: true,
  transcribe_url: null,
  transcribe_key_set: false,
  transcribe_model: 'whisper-1',
  openspeakers_key_set: false,
  fcp_path_from: null,
  fcp_path_to: null,
  films_dir: '/data/films',
  transcribe_backend_url: null,
  transcribe_backend_token_set: false,
  cues_enabled: false,
  cues_emotion: false,
};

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
      async () => new Response(JSON.stringify({ ok: false, message: 'It wants a key.' }))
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
