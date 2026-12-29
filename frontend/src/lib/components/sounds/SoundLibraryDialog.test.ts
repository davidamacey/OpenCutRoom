// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import SoundLibraryDialog from './SoundLibraryDialog.svelte';

const rain = {
  source: 'freesound',
  item_id: '77',
  title: '<img src=x onerror=alert(1)>',
  creator: 'Ann',
  page_url: 'https://freesound.org/s/77/',
  preview_url: 'https://cdn.freesound.org/77.mp3?a=1&b=2',
  seconds: 8.2,
  bpm: null,
  licence: { id: 'CC-BY-4.0', url: 'https://creativecommons.org/x', home_use_only: false },
  credit: '"Rain" by Ann, CC BY 4.0',
  unusable: null,
};
const uncredited = { ...rain, item_id: '78', credit: null, unusable: 'The library gives none.' };
const added = { media_id: 'm1', title: 'Rain', credit: rain.credit, preview: true };

type Request = [path: string, body: unknown];

function server(answers: Record<string, [number, unknown]>) {
  const requests: Request[] = [];
  vi.stubGlobal('fetch', async (input: string, init?: RequestInit) => {
    const path = input.replace(/^.*?\/api/, '');
    requests.push([path, init?.body ? JSON.parse(String(init.body)) : undefined]);
    const [status, body] = answers[path.split('?')[0]];
    return new Response(JSON.stringify(body), { status });
  });
  return requests;
}
const ready: [number, unknown] = [200, { available: true, reason: null }];
const job = (result: unknown): [number, unknown] => [
  202,
  { job: { id: 'j1', state: 'succeeded', progress: 1, result } },
];
const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 10));
  flushSync();
};
const button = (el: HTMLElement, label: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.includes(label))!;

async function open(onclose = () => {}) {
  const session = withPlace({
    projectId: 'p1',
    playhead: 75,
    panel: 'chat',
    project: { branch: '9:16' },
  });
  const el = mountUi(SoundLibraryDialog, { onclose, session });
  await settle();
  return { el, session };
}

async function searchFor(el: HTMLElement, words: string) {
  const input = el.querySelector<HTMLInputElement>('input[type="search"]')!;
  input.value = words;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
  button(el, 'Search').click();
  await settle();
}

beforeAll(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function () {};
  HTMLDialogElement.prototype.close ??= function () {};
});
afterEach(() => vi.unstubAllGlobals());

describe('SoundLibraryDialog', () => {
  it('says that search words leave the house, and sends none before Search', async () => {
    const requests = server({
      '/sounds': ready,
      '/sounds/search': [200, { items: [rain, uncredited], next_cursor: '2' }],
    });
    const { el } = await open();
    expect(el.textContent).toMatch(/search words leave the house: they are sent to Openverse/);
    button(el, 'Sound effects').click();
    button(el, 'Freesound').click();
    flushSync();
    expect(el.textContent).toContain('they are sent to Freesound');
    expect(requests).toEqual([['/sounds', undefined]]);

    await searchFor(el, ' rain ');
    expect(requests[1][0]).toBe('/sounds/search?q=rain&sound=sound_effect&source=freesound');
    // A title is text, never markup, and the preview comes from this server.
    expect(el.querySelector('img')).toBeNull();
    expect(el.querySelector('audio')!.getAttribute('src')).toMatch(
      /\/api\/sounds\/preview\?url=https%3A%2F%2Fcdn\.freesound\.org%2F77\.mp3%3Fa%3D1%26b%3D2$/
    );
    expect(el.querySelector('audio')!.preload).toBe('none');
    const [first, second] = el.querySelectorAll<HTMLElement>('li');
    expect(first.textContent).toContain(`Credit: ${rain.credit}`);
    expect(second.textContent).toContain('Cannot be added. The library gives none.');
    expect(second.querySelector('button')).toBeNull();

    button(el, 'Show more').click();
    await settle();
    expect(requests[2][0]).toContain('&cursor=2');
    expect(el.querySelectorAll('li')).toHaveLength(4);
  });

  it('proposes a sound at the playhead and shows the credit line for the closing card', async () => {
    const requests = server({
      '/sounds': ready,
      '/sounds/search': [200, { items: [rain], next_cursor: null }],
      '/projects/p1/sounds': job({ ...added, change_id: 'c1' }),
    });
    const onclose = vi.fn();
    const { el, session } = await open(onclose);
    await searchFor(el, 'rain');
    button(el, 'Add at 1:15').click();
    await settle();
    const sent = { source: 'freesound', item_id: '77', sound: 'music', at: 75, branch: '9:16' };
    expect(requests.at(-1)).toEqual(['/projects/p1/sounds', sent]);
    expect(el.textContent).toContain('“Rain” waits in Review.');
    expect(el.querySelector('.select-all')!.textContent).toBe(rain.credit);
    button(el, 'Open Review').click();
    expect(session.panel).toBe('review');
    expect(onclose).toHaveBeenCalled();
  });

  it('adds to the media without a change', async () => {
    const requests = server({
      '/sounds': ready,
      '/sounds/search': [200, { items: [rain], next_cursor: null }],
      '/projects/p1/sounds': job({ ...added, change_id: null }),
    });
    const { el } = await open();
    await searchFor(el, 'rain');
    button(el, 'Add to media').click();
    await settle();
    expect(requests.at(-1)![1]).toEqual({ source: 'freesound', item_id: '77', sound: 'music' });
    expect(el.textContent).toContain('is in the project’s media.');
    expect(button(el, 'Open Review')).toBeUndefined();
  });

  it('is off with the reason, and a library without its key says so', async () => {
    server({ '/sounds': [200, { available: false, reason: 'No OpenSoundRoom.' }] });
    const off = await open();
    expect(off.el.textContent).toContain('No OpenSoundRoom.');
    expect(off.el.querySelector('input')).toBeNull();

    const error = { code: 'sound_library_off', message: 'Freesound is not set up.' };
    server({ '/sounds': ready, '/sounds/search': [409, { error }] });
    const { el } = await open();
    await searchFor(el, 'rain');
    expect(el.querySelector('[role="alert"]')!.textContent).toContain('Freesound is not set up.');
  });
});
