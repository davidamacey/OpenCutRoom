// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { Timeline } from '@scarlet/timeline';
import { caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { startHandoff, type Job } from './api.js';
import CaptionLinks from './CaptionLinks.svelte';
import CustomExport from './CustomExport.svelte';
import FilmExport from './FilmExport.svelte';
import HandoffExport from './HandoffExport.svelte';
import Interchange from './Interchange.svelte';
import StillExport from './StillExport.svelte';
import { resultLines } from './results.js';

const job = (over: Partial<Job> = {}) =>
  ({ id: 'j1', state: 'queued', progress: 0, ...over }) as Job;

const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });

const fetchMock = vi.fn<typeof fetch>();

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('fetch', fetchMock);
});
afterEach(() => {
  fetchMock.mockReset();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('export calls', () => {
  it('posts the handoff and returns its job', async () => {
    fetchMock.mockResolvedValue(answer({ job: job() }, 202));

    await expect(startHandoff('p 1', { version: 'v7', processed_audio: true })).resolves.toEqual(
      job()
    );

    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe(`${location.origin}/api/projects/p%201/exports/handoff`);
    expect(init?.method).toBe('POST');
    expect(JSON.parse(String(init?.body))).toEqual({ version: 'v7', processed_audio: true });
  });

  it("throws the server's sentence", async () => {
    fetchMock.mockResolvedValue(
      answer({ error: { code: 'export_not_configured', message: 'set a films folder first' } }, 409)
    );

    await expect(startHandoff('p1', { version: 'v7', processed_audio: false })).rejects.toThrow(
      'set a films folder first'
    );
  });
});

describe('resultLines', () => {
  it('says where the film went and what the library did', () => {
    expect(
      resultLines({ film: 'Trip.mp4', bytes: 2_500_000, ingest: { state: 'left_for_scan' } })
    ).toEqual([
      'Saved Trip.mp4 (2.5 MB) in the films folder.',
      expect.stringContaining('waits for OpenProcessor'),
    ]);
    expect(
      resultLines({ film: 'T.mp4', bytes: 1, ingest: { state: 'failed', message: 'busy' } })[1]
    ).toBe('OpenProcessor did not take it: busy. The film is saved.');
  });

  it('gives the handoff folder as the Mac sees it', () => {
    const lines = resultLines({
      folder: 'Trip 2026-12-22',
      mac_folder: '/Volumes/exports/Trip 2026-12-22',
      files: 3,
      bytes: 7,
      processed_audio: false,
    });

    expect(lines[1]).toContain('/Volumes/exports/Trip 2026-12-22');
    expect(lines[2]).toContain('silent');
    expect(resultLines(null)).toEqual([]);
  });
});

describe('FilmExport', () => {
  const library = {
    openprocessor_url: 'http://op:8000',
    openprocessor_key_set: true,
    op_project: 'family',
    op_films_dir: '/films',
  };

  /** Mounts the card against these settings and returns what an export then posts. */
  async function exportWith(settings: object, before: (el: HTMLElement) => void = () => {}) {
    fetchMock.mockImplementation(async (url) =>
      String(url).endsWith('/api/settings') ? answer(settings) : answer({ job: job() }, 202)
    );
    const el = mountUi(FilmExport, { projectId: 'p1', version: 'v7' });
    await vi.advanceTimersByTimeAsync(0);
    before(el);
    flushSync();
    el.querySelector<HTMLButtonElement>('button.btn-primary')!.click();
    await vi.advanceTimersByTimeAsync(0);
    const post = fetchMock.mock.calls.find(([, init]) => init?.method === 'POST')!;
    return { el, body: JSON.parse(String(post[1]?.body)) as unknown };
  }

  const box = (el: HTMLElement) => el.querySelector<HTMLInputElement>('input[type="checkbox"]')!;

  it('exports the shown version with the chosen level and library choice', async () => {
    const { el, body } = await exportWith(library, (el) =>
      el.querySelector<HTMLButtonElement>('[data-value="original"]')!.click()
    );
    expect(box(el).checked).toBe(true);
    expect(body).toEqual({ version: 'v7', quality: 'original', ingest: true });
  });

  it('keeps the film out of the library when the box is cleared', async () => {
    const { body } = await exportWith(library, (el) => box(el).click());
    expect(body).toMatchObject({ ingest: false });
  });

  it('does not tick, or send, when OpenProcessor is not set up', async () => {
    const { el, body } = await exportWith({
      openprocessor_url: null,
      openprocessor_key_set: false,
    });
    expect([box(el).checked, box(el).disabled]).toEqual([false, true]);
    expect(el.querySelector('a[href="/settings"]')).not.toBeNull();
    expect(body).toMatchObject({ ingest: false });
  });

  it('names what the server still needs before films can be sent', async () => {
    const { el, body } = await exportWith({ ...library, op_project: null });
    expect([box(el).checked, box(el).disabled]).toEqual([false, true]);
    expect(el.textContent).toContain('CUTROOM_OP_PROJECT');
    expect(body).toMatchObject({ ingest: false });
  });
});

describe('HandoffExport', () => {
  it('asks for the handoff of the shown version and its mix', async () => {
    fetchMock.mockResolvedValue(answer({ job: job() }, 202));
    const el = mountUi(HandoffExport, { projectId: 'p1', version: 'v7', mix: '9:16' });

    el.querySelector<HTMLButtonElement>('button.btn-primary')!.click();
    await vi.advanceTimersByTimeAsync(0);

    expect(JSON.parse(String(fetchMock.mock.calls[0][1]?.body))).toEqual({
      version: 'v7',
      branch: '9:16',
      processed_audio: false,
    });
  });
});

describe('CustomExport', () => {
  const props = { projectId: 'p1', version: 'v7', name: 'Trip', duration: 60, from: '', to: '' };
  const choose = (el: HTMLElement, preset: string) => {
    const select = el.querySelector<HTMLSelectElement>('select')!;
    select.value = preset;
    select.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
  };

  const rendered = (state: string) => ({
    id: 'rnd_1',
    version: 'v7',
    state,
    progress: 0,
    exportOptions: { format: 'prores422' },
  });

  it('asks the engine for the chosen preset and offers only what its format takes', async () => {
    fetchMock.mockImplementation(async () => answer({ renders: [] }));
    const el = mountUi(CustomExport, { ...props, from: '0:05.000', to: '0:08.000' });
    await vi.advanceTimersByTimeAsync(0);
    expect(el.textContent).toContain('Constant quality');

    choose(el, 'prores422');
    expect(el.textContent).not.toContain('Constant quality');
    fetchMock.mockImplementation(async (url) =>
      String(url).includes('/renders/')
        ? answer({ render: rendered('done'), waited: true })
        : answer({ render: rendered('queued'), renders: [] })
    );
    el.querySelector<HTMLButtonElement>('button.btn-primary')!.click();
    await vi.advanceTimersByTimeAsync(0);

    const post = fetchMock.mock.calls.find(([, init]) => init?.method === 'POST')!;
    expect(String(post[0])).toBe(`${location.origin}/engine/api/projects/p1/renders`);
    expect(JSON.parse(String(post[1]?.body))).toMatchObject({
      kind: 'export',
      version: 'v7',
      range: { start: 5, end: 8 },
      exportOptions: { format: 'prores422' },
    });
    const link = el.querySelector<HTMLAnchorElement>('a[download="Trip-v7.mov"]');
    expect(link?.getAttribute('href')).toContain('/engine/api/renders/rnd_1/file');
  });
});

describe('StillExport', () => {
  it('links the full-size frame at the time given', () => {
    const el = mountUi(StillExport, {
      projectId: 'p1',
      version: 'v7',
      name: 'Trip',
      fps: 30,
      duration: 60,
      at: '0:02.000',
    });
    const link = el.querySelector<HTMLAnchorElement>('a[download]')!;
    expect(link.getAttribute('href')).toBe(
      `${location.origin}/engine/api/projects/p1/versions/v7/frame?frame=60&w=full`
    );
    expect(link.getAttribute('download')).toBe('Trip-v7-frame-60.png');
  });
});

describe('Interchange', () => {
  it('links the edit decision list and the OTIO file of the shown version', () => {
    const el = mountUi(Interchange, { projectId: 'p1', version: 'v7', mix: '9:16' });
    const hrefs = [...el.querySelectorAll<HTMLAnchorElement>('a[download]')].map((a) =>
      a.getAttribute('href')
    );
    expect(hrefs).toEqual([
      `${location.origin}/engine/api/projects/p1/versions/v7/export.edl?branch=9%3A16`,
      `${location.origin}/engine/api/projects/p1/versions/v7/export.otio?branch=9%3A16`,
    ]);
  });
});

describe('CaptionLinks', () => {
  const cut = Timeline.parse(
    timeline([
      track('v1', 'video', [media('a', 0, 0, 20)]),
      track('c1', 'caption', [caption('c', 3, 6, 'Hello')]),
      track('c2', 'caption', [caption('d', 15, 18, 'Later')]),
      { ...track('c3', 'caption', [caption('e', 3, 6, 'Off')]), hidden: true },
    ])
  );
  const open = (from: string, to: string) =>
    mountUi(CaptionLinks, {
      projectId: 'p1',
      version: 'v7',
      timeline: cut,
      fps: 30,
      duration: 20,
      from,
      to,
    });
  const links = (el: HTMLElement) =>
    [...el.querySelectorAll<HTMLAnchorElement>('a[download]')].map((a) => {
      const url = new URL(a.href);
      return `${url.pathname.split('/').at(-1)}?${url.searchParams}`;
    });

  it('downloads the whole track when no range is set', () => {
    expect(links(open('', ''))).toEqual([
      'export.srt?trackId=c1',
      'export.vtt?trackId=c1',
      'export.srt?trackId=c2',
      'export.vtt?trackId=c2',
    ]);
  });

  it('asks for the chosen range on whole frames, as the video export does', () => {
    const el = open('0:02.010', '0:08.000');
    expect(links(el)).toEqual([
      'export.srt?trackId=c1&start=2&end=8',
      'export.vtt?trackId=c1&start=2&end=8',
    ]);
    expect(el.textContent).toContain('0:02.000 to 0:08.000');
    expect(el.textContent).toContain('No captions in this range.');
  });

  it('runs to the end of the video when only the start is set', () => {
    expect(links(open('0:14.000', ''))).toEqual([
      'export.srt?trackId=c2&start=14&end=20',
      'export.vtt?trackId=c2&start=14&end=20',
    ]);
  });

  it('offers no file for a range it cannot read, rather than the whole track', () => {
    const el = open('0:08.000', '0:02.000');
    expect(links(el)).toEqual([]);
    expect(el.textContent).toContain('the end must come after the start');
  });
});
