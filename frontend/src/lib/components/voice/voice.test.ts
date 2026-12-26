// @vitest-environment jsdom
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { Project } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { mountUi } from '#lib/test/mountUi.js';
import CleanAudioAction from './CleanAudioAction.svelte';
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
    const session = { projectId: 'p1', playhead: 75, panel: 'chat', project: onMix };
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

  it("shows the server's reason when the voices cannot be listed", async () => {
    server(() => [
      409,
      { error: { code: 'not_configured', message: 'OpenSpeakers is not set up.' } },
    ]);
    const el = mountUi(NarrationDialog, {
      onclose: () => {},
      session: { projectId: 'p1', playhead: 0, panel: 'chat', project: onMix },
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
        ? [200, { clean: yes, separate: { ready: false, reason: 'No.' }, narrate: yes }]
        : [202, { job: succeeded }]
    );
    const el = mountUi(CleanAudioAction, { session });
    await settle();
    expect(el.querySelector('input')).toBeNull();
    button(el, 'Clean with OpenAudio').click();
    await settle();
    expect(requests.at(-1)).toEqual([
      '/projects/p1/audio/clean',
      { clip_id: 'c1', branch: '9:16' },
    ]);
    expect(el.textContent).toContain('The new sound waits in Review.');
    button(el, 'Open Review').click();
    expect(session.panel).toBe('review');
  });

  it('says why it cannot clean, and shows a failed job', async () => {
    const off = { ready: false, reason: 'This audio engine does not offer noise removal yet.' };
    server(() => [200, { clean: off, separate: off, narrate: off }]);
    const el = mountUi(CleanAudioAction, { session });
    await settle();
    expect(button(el, 'Clean with OpenAudio').disabled).toBe(true);
    expect(el.textContent).toContain('does not offer noise removal');

    server((path) =>
      path === '/voice/capabilities'
        ? [200, { clean: yes, separate: yes, narrate: yes }]
        : [202, { job: { id: 'j2', state: 'failed', progress: 0, error: 'The clip is muted.' } }]
    );
    const other = mountUi(CleanAudioAction, { session });
    await settle();
    button(other, 'Clean with OpenAudio').click();
    await settle();
    expect(other.querySelector('[role="alert"]')?.textContent).toContain('The clip is muted.');
  });
});
