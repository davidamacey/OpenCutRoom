// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { Project } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import CleanAudioAction from './CleanAudioAction.svelte';
import FitMusicAction from './FitMusicAction.svelte';
import NarrationDialog from './NarrationDialog.svelte';

type Request = [path: string, body: unknown];

function server(answer: (path: string) => [number, unknown]) {
  const requests: Request[] = [];
  vi.stubGlobal('fetch', async (input: string, init?: RequestInit) => {
    const path = input.replace(/^.*?\/api/, '');
    requests.push([path, init?.body ? JSON.parse(String(init.body)) : undefined]);
    const [status, body] = answer(path);
    return new Response(JSON.stringify(body), { status });
  });
  return requests;
}

/** The mix on screen: a job started here belongs to it, whichever is open when the job ends. */
const onMix = { branch: '9:16' } as unknown as Project;
const succeeded = { id: 'j1', state: 'succeeded', progress: 1, result: { change_id: 'c' } };
const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 10));
  flushSync();
};
const button = (el: HTMLElement, label: string) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.includes(label))!;

beforeAll(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function () {};
  HTMLDialogElement.prototype.close ??= function () {};
});
afterEach(() => vi.unstubAllGlobals());

describe('NarrationDialog', () => {
  const voice = {
    model: 'kokoro',
    model_name: 'Kokoro',
    id: 'af_heart',
    name: 'Heart',
    language: 'en',
    saved: false,
    max_chars: 4096,
  };

  it('narrates the typed text at the playhead with the listed voice', async () => {
    const requests = server((path) =>
      path.startsWith('/voice/voices')
        ? [200, { items: [voice], next_cursor: null }]
        : [202, { job: succeeded }]
    );
    const session = withPlace({ projectId: 'p1', playhead: 75, panel: 'chat', project: onMix });
    const onclose = vi.fn();
    const el = mountUi(NarrationDialog, { onclose, session });
    await settle();
    expect(el.querySelector('option')?.textContent).toBe('Heart (en)');
    expect(button(el, 'Add at').disabled).toBe(true);
    const text = el.querySelector('textarea')!;
    text.value = ' Summer at the lake. ';
    text.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    button(el, 'Add at').click();
    await settle();
    expect(requests.at(-1)).toEqual([
      '/projects/p1/audio/narrate',
      {
        model: 'kokoro',
        voice: 'af_heart',
        text: 'Summer at the lake.',
        speed: 1,
        at: 75,
        branch: '9:16',
      },
    ]);
    // Proposed, not in the cut: only Keep in the review puts it there.
    expect(el.textContent).toContain('The narration for 1:15.0 waits in Review.');
    button(el, 'Open Review').click();
    expect(session.panel).toBe('review');
    expect(onclose).toHaveBeenCalled();
  });

  it('shows the licence of the chosen voice, its credit line and what it does not allow', async () => {
    const licence = {
      id: 'Fish Audio Research License',
      url: 'https://example.org/fish',
      non_commercial: true,
      credit: 'Built with Fish Audio',
    };
    const free = { id: 'Apache-2.0', url: null, non_commercial: false, credit: null };
    const fish = { ...voice, model: 'fish-speech-s2', model_name: 'Fish', id: 'f', licence };
    const items = [fish, { ...voice, licence: free }];
    server(() => [200, { items, next_cursor: null }]);
    const el = mountUi(NarrationDialog, {
      onclose: () => {},
      session: withPlace({ projectId: 'p1', playhead: 0, panel: 'chat', project: onMix }),
    });
    await settle();
    expect(el.querySelector('a[href="https://example.org/fish"]')?.textContent).toBe(licence.id);
    expect(el.textContent).toContain('non-commercial use only');
    expect(el.textContent).toContain('Built with Fish Audio');
    expect(el.textContent).toContain('AI-generated');

    const select = el.querySelector('select')!;
    select.value = 'kokoro|af_heart';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(el.textContent).toContain('Apache-2.0');
    expect(el.textContent).not.toContain('non-commercial');
    expect(el.textContent).not.toContain('Fish Audio');
  });

  it("shows the server's reason when the voices cannot be listed", async () => {
    server(() => [
      409,
      { error: { code: 'not_configured', message: 'OpenSpeakers is not set up.' } },
    ]);
    const el = mountUi(NarrationDialog, {
      onclose: () => {},
      session: withPlace({ projectId: 'p1', playhead: 0, panel: 'chat', project: onMix }),
    });
    await settle();
    expect(el.querySelector('[role="alert"]')?.textContent).toContain(
      'OpenSpeakers is not set up.'
    );
  });
});

describe('CleanAudioAction', () => {
  const session = {
    projectId: 'p1',
    timeline: { tracks: [{ clips: [{ id: 'c1', kind: 'media' }] }] },
    selectedClipIds: ['c1'],
    panel: 'clip',
    project: onMix,
  };
  const yes = { ready: true, reason: null };

  it('cleans the selected clip', async () => {
    const requests = server((path) =>
      path === '/voice/capabilities'
        ? [
            200,
            { clean: yes, separate: { ready: false, reason: 'No model for it.' }, narrate: yes },
          ]
        : [202, { job: succeeded }]
    );
    const el = mountUi(CleanAudioAction, { session });
    await settle();
    expect(el.querySelector('input')).toBeNull();
    expect(el.textContent).toContain('No model for it.');
    button(el, 'Clean the sound').click();
    await settle();
    expect(requests.at(-1)).toEqual([
      '/projects/p1/audio/clean',
      { clip_id: 'c1', branch: '9:16' },
    ]);
    expect(el.textContent).toContain('The new sound waits in Review.');
    button(el, 'Open Review').click();
    expect(session.panel).toBe('review');
  });

  it('separates with the chosen quality, and tries another take of the same request', async () => {
    const requests = server((path) =>
      path === '/voice/capabilities'
        ? [200, { clean: yes, separate: yes, narrate: yes }]
        : [202, { job: succeeded }]
    );
    const el = mountUi(CleanAudioAction, { session: { ...session } });
    await settle();
    const quality = el.querySelector('select')!;
    expect(quality.selectedOptions[0]?.textContent).toBe('Balanced');
    expect(el.textContent).not.toContain('Try another take');
    const type = (value: string) => {
      const input = el.querySelector('input')!;
      input.value = value;
      input.dispatchEvent(new Event('input', { bubbles: true }));
      flushSync();
    };
    type('wind');
    quality.value = 'best';
    quality.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    button(el, 'Remove it').click();
    await settle();
    const asked = [
      '/projects/p1/audio/separate',
      { clip_id: 'c1', prompt: 'wind', keep: 'rest', preset: 'best', branch: '9:16' },
    ];
    expect(requests.at(-1)).toEqual(asked);
    // The take repeats what was asked, not what the box says by now; no seed, so the engine draws one.
    type('a dog');
    const before = requests.length;
    button(el, 'Try another take').click();
    await settle();
    expect(requests[before]).toEqual(asked);
  });

  it('says why it cannot clean, and shows a failed job', async () => {
    const off = { ready: false, reason: 'This audio engine does not offer noise removal yet.' };
    server(() => [200, { clean: off, separate: off, narrate: off }]);
    const el = mountUi(CleanAudioAction, { session });
    await settle();
    expect(button(el, 'Clean the sound').disabled).toBe(true);
    expect(el.textContent).toContain('does not offer noise removal');

    server((path) =>
      path === '/voice/capabilities'
        ? [200, { clean: yes, separate: yes, narrate: yes }]
        : [202, { job: { id: 'j2', state: 'failed', progress: 0, error: 'The clip is muted.' } }]
    );
    const other = mountUi(CleanAudioAction, { session });
    await settle();
    button(other, 'Clean the sound').click();
    await settle();
    expect(other.querySelector('[role="alert"]')?.textContent).toContain('The clip is muted.');
  });
});

describe('FitMusicAction', () => {
  const session = (picked: string) => ({
    projectId: 'p1',
    timeline: {
      tracks: [
        { kind: 'video', clips: [{ id: 'c1', kind: 'media' }] },
        { kind: 'audio', clips: [{ id: 's1', kind: 'media' }] },
      ],
    },
    selectedClipIds: [picked],
    panel: 'clip',
    project: onMix,
  });
  const fitted = { ...succeeded, result: { change_id: 'c', length_s: 30.52 } };

  it('fits the selected song to the picture, or to the length typed', async () => {
    const requests = server(() => [202, { job: fitted }]);
    const song = session('s1');
    const el = mountUi(FitMusicAction, { session: song });
    button(el, 'Fit music').click();
    await settle();
    expect(requests.at(-1)).toEqual(['/projects/p1/audio/fit', { clip_id: 's1', branch: '9:16' }]);
    expect(el.textContent).toContain('now 30.5 seconds long, waits in Review.');

    const length = el.querySelector('input')!;
    length.value = '42.5';
    length.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    button(el, 'Fit music').click();
    await settle();
    expect(requests.at(-1)?.[1]).toEqual({ clip_id: 's1', target_s: 42.5, branch: '9:16' });
    button(el, 'Open Review').click();
    expect(song.panel).toBe('review');
  });

  it('says why a song cannot be fitted, and is not there for a picture', async () => {
    const error = 'The song is too short.';
    server(() => [202, { job: { id: 'j', state: 'failed', progress: 0, error } }]);
    const el = mountUi(FitMusicAction, { session: session('s1') });
    button(el, 'Fit music').click();
    await settle();
    expect(el.querySelector('[role="alert"]')?.textContent).toContain('too short');
    expect(mountUi(FitMusicAction, { session: session('c1') }).querySelector('button')).toBeNull();
  });
});
