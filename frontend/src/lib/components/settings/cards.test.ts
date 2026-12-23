// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import FoldersCard from './FoldersCard.svelte';
import SuiteCard from './SuiteCard.svelte';
import type { Settings } from './api.js';

const settings: Settings = {
  openprocessor_url: null,
  openprocessor_key_set: false,
  hearth_url: 'http://hearth:8000',
  hearth_key_set: true,
  transcribe_url: null,
  transcribe_key_set: false,
  fcp_path_from: null,
  fcp_path_to: null,
  films_dir: '/data/films',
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
