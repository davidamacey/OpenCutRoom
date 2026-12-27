// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { failure, fakeServer, job, type Answer } from '#lib/test/fakeServer.js';
import { mountUi } from '#lib/test/mountUi.js';
import MakeVideo from './MakeVideo.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));

afterEach(() => {
  vi.unstubAllGlobals();
  localStorage.clear();
});

const settings = (write: boolean, url: string | null = 'http://op.local') => ({
  openprocessor_url: url,
  openprocessor_write_key_set: write,
});
const tile = (id: string, alt: string) => ({
  image_id: id,
  kind: 'photo',
  alt,
  taken_local: null,
  duration_s: null,
  moment: null,
});
const chip = {
  chip_id: 'c1',
  kind: 'place',
  label: 'Portugal',
  typed: 'portugal',
  applied: true,
  alternatives: [],
};

function routes(write = true, more: Record<string, Answer> = {}): Record<string, Answer> {
  return {
    'GET /api/settings': settings(write),
    'GET /api/op/projects': { items: [{ id: 'family', name: 'Family', image_count: 2 }] },
    'GET /api/op/music': { items: [], next_cursor: null, note: null },
    'GET /api/op/understand': {
      q: 'sea',
      filter: { place: ['country:PT'] },
      chips: [chip],
      left_out: [],
      unsure: false,
    },
    'GET /api/op/moments': {
      items: [tile('a', 'Tram'), tile('b', 'Waves')],
      next_cursor: null,
    },
    'POST /engine/api/projects': { project: { id: 'p1' } },
    'POST /api/projects/p1/pull': { job: job('j1', 'queued') },
    'GET /api/jobs/j1': job('j1', 'failed', undefined, 'The library did not answer.'),
    'POST /api/op/memories/from_prompt': { job: job('j3', 'queued') },
    'GET /api/jobs/j3': job('j3', 'succeeded', {
      memory_id: 'mem1',
      title: 'The sea',
      photos: 12,
    }),
    ...more,
  };
}

const text = (el: HTMLElement) => el.textContent!.replace(/\s+/g, ' ');
const named = (el: HTMLElement, name: string) =>
  [...el.querySelectorAll('button')].find(
    (b) => (b.getAttribute('aria-label') ?? b.textContent!.trim()) === name
  );
const shown = (el: HTMLElement, what: string) => vi.waitFor(() => expect(text(el)).toContain(what));
const press = async (el: HTMLElement, name: string) => {
  await vi.waitFor(() => expect(named(el, name)?.disabled).toBe(false));
  named(el, name)!.click();
  flushSync();
};
function type(el: HTMLElement, words: string) {
  const box = el.querySelector('textarea')!;
  box.value = words;
  box.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}
async function find(el: HTMLElement) {
  await vi.waitFor(() => expect(named(el, 'Find picks')).toBeDefined());
  type(el, 'the sea in portugal');
  await press(el, 'Find picks');
  await shown(el, '2 picks');
}

describe('MakeVideo without a library', () => {
  it('takes files, says what a library would add, and asks the library nothing', async () => {
    const { sent } = fakeServer({ 'GET /api/settings': settings(false, null) });
    const el = mountUi(MakeVideo);
    await shown(el, 'With a photo library');
    expect(el.querySelector('input[type="file"]')).not.toBeNull();
    expect(el.querySelector('a[href="/settings"]')).not.toBeNull();
    expect(named(el, 'Find picks')).toBeUndefined();
    expect(named(el, 'Draft it in the library')).toBeUndefined();
    expect(sent.map((s) => s.path)).toEqual(['/api/settings']);
  });

  it('keeps taking files when the library does not answer', async () => {
    fakeServer({
      'GET /api/settings': settings(true),
      'GET /api/op/projects': failure(502, 'op_error', 'OpenProcessor did not answer.'),
    });
    const el = mountUi(MakeVideo);
    await shown(el, 'OpenProcessor did not answer.');
    expect(el.querySelector('input[type="file"]')).not.toBeNull();
  });
});

describe('MakeVideo with a library', () => {
  it('shows the chips and picks, and copies nothing before the approval', async () => {
    const { writes } = fakeServer(routes());
    const el = mountUi(MakeVideo);
    await find(el);
    expect(named(el, 'Remove Portugal')).toBeDefined();
    expect(text(el)).toContain('copies these 2 picks from Family');
    expect(writes()).toEqual([]);
  });

  it('copies only what was not pruned, once approved, and keeps the project when that fails', async () => {
    const { writes, sent } = fakeServer(routes());
    const el = mountUi(MakeVideo);
    await find(el);
    await press(el, 'Remove pick 1: Tram');
    await shown(el, '1 pick');
    await press(el, 'Make the video');

    await shown(el, 'The library did not answer.');
    expect(sent.find((s) => s.path === '/api/projects/p1/pull')!.body).toEqual({
      op_project: 'family',
      item_ids: ['b'],
    });
    expect(writes()).toEqual(['POST /engine/api/projects', 'POST /api/projects/p1/pull']);
    expect(named(el, 'Try again')).toBeDefined();
    expect(el.querySelector('a[href="/p/p1"]')).not.toBeNull();
  });

  it('picks a run up after a reload without copying again', async () => {
    const { writes } = fakeServer(routes());
    const first = mountUi(MakeVideo);
    await find(first);
    await press(first, 'Make the video');
    await shown(first, 'The library did not answer.');
    const before = writes().length;

    const again = mountUi(MakeVideo);
    await shown(again, 'The library did not answer.');
    expect(writes()).toHaveLength(before);
    await press(again, 'Start over');
    await vi.waitFor(() => expect(named(again, 'Find picks')).toBeDefined());
    expect(localStorage.getItem('cutroom.make-video')).toBeNull();
  });
});

describe('Draft it in the library', () => {
  it('is absent without a write key', async () => {
    fakeServer(routes(false));
    const el = mountUi(MakeVideo);
    await find(el);
    expect(named(el, 'Draft it in the library')).toBeUndefined();
  });

  it('says what goes where, and one press sends one request', async () => {
    const { sent } = fakeServer(routes());
    const el = mountUi(MakeVideo);
    await find(el);
    expect(text(el)).toContain(
      'Sends your sentence, and nothing else, to the library Family at http://op.local'
    );
    await press(el, 'Draft it in the library');
    named(el, 'Draft it in the library')!.click();
    await shown(el, 'The library made the memory “The sea” with 12 pictures.');
    const asked = sent.filter((s) => s.path === '/api/op/memories/from_prompt');
    expect(asked).toHaveLength(1);
    expect(asked[0]!.body).toMatchObject({
      op_project: 'family',
      prompt: 'the sea in portugal',
      length: 'standard',
      request_id: expect.stringMatching(/^[0-9a-f]{32}$/),
    });
  });
});
