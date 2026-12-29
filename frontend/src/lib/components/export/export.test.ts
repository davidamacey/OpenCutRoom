// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { applyOps, Timeline } from '@scarlet/timeline';
import { makeOps } from '#lib/timeline/compound.js';
import { adjustment, caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { startHandoff, type Job } from './api.js';
import CaptionLinks from './CaptionLinks.svelte';
import CustomExport from './CustomExport.svelte';
import FilmExport from './FilmExport.svelte';
import HandoffExport from './HandoffExport.svelte';
import Interchange from './Interchange.svelte';
import LoudnessSetup from './LoudnessSetup.svelte';
import PlatformSetup from './PlatformSetup.svelte';
import StillExport from './StillExport.svelte';
import { resultLines, resultWarnings } from './results.js';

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

describe('the report of a film', () => {
  const figures = {
    duration: 10,
    frames: 300,
    width: 1920,
    height: 1080,
    fps: 30,
    sampleRate: 48000,
    audioChannels: 2,
    integratedLufs: -14,
    truePeakDbtp: -1,
  };
  const matches = { duration: true, frames: true, size: true, fps: true, sound: true };
  const none = { count: 0, seconds: 0, longest: [] };
  const film = (report: object) => ({
    film: 'T.mp4',
    bytes: 1,
    ingest: { state: 'not_requested' },
    report,
  });
  const ready = (over: object = {}) =>
    film({
      state: 'ready',
      file: figures,
      settings: figures,
      matches,
      black: none,
      frozen: none,
      ...over,
    });

  it('says a file that matches its mix was checked, with no warning', () => {
    expect(resultWarnings(ready())).toEqual([]);
    expect(resultLines(ready())).toContain(
      'Checked: the length, picture and sound of the file match the mix.'
    );
  });

  it('warns of each thing the file has that its mix does not ask for', () => {
    const result = ready({
      file: { ...figures, width: 1280, height: 720, integratedLufs: -19.4, truePeakDbtp: 0.3 },
      matches: { ...matches, size: false, integratedLufs: false, truePeakDbtp: false },
      black: { count: 2, seconds: 3.5, longest: [] },
    });

    expect(resultWarnings(result)).toEqual([
      'The picture is 1280x720; the mix is 1920x1080.',
      'The loudness is -19.4 LUFS; the mix asks for -14 LUFS.',
      'The true peak is 0.3 dBTP, over the mix limit of -1 dBTP.',
      '2 stretches of black, 3.5 s in all.',
    ]);
    expect(resultLines(result).join(' ')).not.toContain('Checked');
  });

  it('warns when the file could not be measured, whole or in part', () => {
    expect(
      resultWarnings(film({ state: 'unavailable', problem: 'This file couldn’t be read.' }))
    ).toEqual(['The file was not checked: This file couldn’t be read.']);
    expect(resultWarnings(ready({ problem: 'The loudness couldn’t be measured.' }))).toEqual([
      'The loudness couldn’t be measured.',
    ]);
    expect(resultWarnings(film({ state: 'measuring' }))).toEqual([
      'The file was not checked: the engine was still measuring it.',
    ]);
  });

  it('notes held pictures without calling them a fault', () => {
    const result = ready({ frozen: { count: 1, seconds: 2, longest: [] } });
    expect(resultWarnings(result)).toEqual([]);
    expect(resultLines(result)).toContain(
      '1 stretch holds still, 2 s in all, as stills and freeze frames do.'
    );
  });
});

describe('FilmExport of several mixes', () => {
  const others = [
    { name: '9:16', head: 'v9', shape: '9:16' },
    { name: 'Teaser', head: null, shape: '16:9' },
  ];
  const mounted = async () => {
    const el = mountUi(FilmExport, {
      projectId: 'p1',
      version: 'v7',
      mix: 'main',
      shape: '16:9',
      others,
    });
    await vi.advanceTimersByTimeAsync(0);
    return el;
  };
  const mixBox = (el: HTMLElement, name: string) =>
    [...el.querySelectorAll('fieldset label')]
      .find((label) => label.textContent?.includes(name))!
      .querySelector<HTMLInputElement>('input')!;
  const exportButton = (el: HTMLElement) =>
    el.querySelector<HTMLButtonElement>('button.btn-primary')!;
  const posted = () => {
    const post = fetchMock.mock.calls.find(([, init]) => init?.method === 'POST')!;
    return JSON.parse(String(post[1]?.body)) as { mixes: unknown };
  };

  it('asks for each ticked mix at its own version, and follows a job for each', async () => {
    fetchMock.mockImplementation(async (url, init) => {
      if (String(url).endsWith('/api/settings')) return answer({});
      if (init?.method === 'POST')
        return answer({ jobs: [job({ id: 'a' }), job({ id: 'b' })], not_queued: [] }, 202);
      const id = String(url).split('/').at(-1)!;
      return answer(job({ id, state: 'running' }));
    });
    const el = await mounted();
    expect(mixBox(el, 'Main (16:9)').checked).toBe(true);
    expect(mixBox(el, 'Teaser').disabled).toBe(true);
    mixBox(el, '9:16').click();
    flushSync();
    expect(exportButton(el).textContent).toContain('Export 2 films');
    exportButton(el).click();
    await vi.advanceTimersByTimeAsync(0);

    expect(posted().mixes).toEqual([
      { mix: 'main', version: 'v7' },
      { mix: '9:16', version: 'v9' },
    ]);
    const films = [...el.querySelectorAll('[role="group"][aria-label^="Film of"]')];
    expect(films.map((f) => f.getAttribute('aria-label'))).toEqual([
      'Film of Main',
      'Film of 9:16',
    ]);
    // Each has its own cancel.
    films[1]!.querySelector<HTMLButtonElement>('button')!.click();
    await vi.advanceTimersByTimeAsync(0);
    const cancels = fetchMock.mock.calls
      .map(([url]) => String(url))
      .filter((u) => u.includes('cancel'));
    expect(cancels).toEqual([`${location.origin}/api/jobs/b/cancel`]);
  });

  it('names the mixes a full queue did not take', async () => {
    fetchMock.mockImplementation(async (url) =>
      String(url).endsWith('/api/settings')
        ? answer({})
        : answer({ jobs: [job({ state: 'succeeded' })], not_queued: ['9:16'] }, 202)
    );
    const el = await mounted();
    mixBox(el, '9:16').click();
    flushSync();
    exportButton(el).click();
    await vi.advanceTimersByTimeAsync(0);

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('Not queued: 9:16.');
  });

  it('asks for nothing when no mix is ticked', async () => {
    fetchMock.mockImplementation(async () => answer({}));
    const el = await mounted();
    mixBox(el, 'Main').click();
    flushSync();
    exportButton(el).click();
    await vi.advanceTimersByTimeAsync(0);

    expect(fetchMock.mock.calls.filter(([, init]) => init?.method === 'POST')).toEqual([]);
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
      String(url).endsWith('/api/settings')
        ? answer(settings)
        : answer({ jobs: [job()], not_queued: [] }, 202)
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
    expect(body).toEqual({
      mixes: [{ mix: 'main', version: 'v7' }],
      quality: 'original',
      ingest: true,
    });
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
  const open = (...looks: ReturnType<typeof adjustment>[]) =>
    mountUi(Interchange, {
      projectId: 'p1',
      version: 'v7',
      mix: '9:16',
      timeline: timeline([
        track('v1', 'video', [media('a', 0, 0, 20)]),
        track('v2', 'video', looks),
      ]),
    });

  it('says which adjustment clips the files leave out, and nothing for one that shows nothing', () => {
    const said = (...looks: ReturnType<typeof adjustment>[]) =>
      open(...looks).textContent!.replace(/\s+/g, ' ');
    expect(said(adjustment('x', 0, 4), adjustment('y', 6, 9))).toContain(
      'Left out of both, and of the Final Cut folder: 2 adjustment clips.'
    );
    expect(said(adjustment('x', 0, 4, { effects: [] }))).not.toContain('Left out');
    expect(said()).not.toContain('Left out');
  });

  it('says compound clips go out as the clips inside, and what is left out', () => {
    const cut = timeline([
      track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 0, 4)]),
      track('v2', 'video', [adjustment('look', 0, 4)]),
    ]);
    const { ops, clipId } = makeOps(cut, ['a', 'look']);
    const said = (patch: Record<string, unknown>) => {
      const whole = applyOps(cut, [...ops, { op: 'updateClip', clipId, patch }]);
      const props = { projectId: 'p1', version: 'v7', mix: 'main', timeline: whole };
      return mountUi(Interchange, props).textContent!.replace(/\s+/g, ' ');
    };
    expect(said({})).toMatch(
      /0:00\S* Compound clip “Compound clip”: written as the clips inside it(?!,)/
    );
    expect(said({})).toContain('1 adjustment clip.');
    expect(said({ opacity: 0.5 })).toContain('the clips inside it, without its opacity');
    expect(said({ reverse: true })).toContain('it plays backwards, so it is left out');
  });

  it('links the edit decision list and the OTIO file of the shown version', () => {
    const el = open();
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

describe('PlatformSetup', () => {
  it('says what a platform sets, with its page, before anything changes', () => {
    const el = mountUi(PlatformSetup, { projectId: 'p1', onchange: vi.fn() });
    const select = el.querySelector<HTMLSelectElement>('select')!;
    expect([...select.options].map((o) => o.label)).toEqual([
      'YouTube',
      'Shorts',
      'Reels',
      'TikTok',
    ]);
    select.value = 'shorts';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();

    expect(el.textContent).toContain('9:16, 1080x1920, -14 LUFS');
    expect(el.querySelector('a[target="_blank"]')?.getAttribute('href')).toBe(
      'https://support.google.com/youtube/answer/15424877'
    );
    expect(el.querySelector('button')?.textContent).toContain('Set up the Shorts mix');
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('says why when the mix could not be set up, and reads nothing again', async () => {
    fetchMock.mockResolvedValue(answer({ error: { code: 'x', message: 'no such video' } }, 404));
    const onchange = vi.fn();
    const el = mountUi(PlatformSetup, { projectId: 'p1', onchange });

    el.querySelector<HTMLButtonElement>('button')!.click();
    await vi.advanceTimersByTimeAsync(0);

    expect(el.querySelector('[role="alert"]')).not.toBeNull();
    expect(onchange).not.toHaveBeenCalled();
  });
});

describe('LoudnessSetup', () => {
  const mix = (audioEffects: object[] = []) => ({ ...timeline([]), version: 'v7', audioEffects });
  const open = (audioEffects?: object[], onchange = vi.fn()) =>
    mountUi(LoudnessSetup, {
      projectId: 'p1',
      timeline: mix(audioEffects) as ReturnType<typeof timeline>,
      onchange,
    });
  const box = (el: HTMLElement) => el.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  const sent = () => JSON.parse(String(fetchMock.mock.calls[0]![1]?.body));

  it('leaves a mix as it is until asked, and says what that means', () => {
    const el = open();

    expect(box(el).checked).toBe(false);
    expect(el.textContent).toContain('exports carry the sound as it is');
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it('saves a -14 LUFS target on the whole mix when ticked', async () => {
    fetchMock.mockResolvedValue(answer({}, 201));
    const onchange = vi.fn();
    const el = open([], onchange);

    box(el).click();
    await vi.advanceTimersByTimeAsync(0);

    expect(sent()).toMatchObject({
      fromVersion: 'v7',
      ops: [
        {
          op: 'setTimeline',
          patch: { audioEffects: [{ type: 'loudnorm', params: { i: -14 }, enabled: true }] },
        },
      ],
    });
    expect(onchange).toHaveBeenCalled();
  });

  it('shows the target a mix has, and takes it off to export the sound untouched', async () => {
    fetchMock.mockResolvedValue(answer({}, 201));
    const el = open([{ type: 'loudnorm', params: { i: -16 }, enabled: true }]);

    expect(box(el).checked).toBe(true);
    expect(el.textContent).toContain('-16 LUFS');
    box(el).click();
    await vi.advanceTimersByTimeAsync(0);

    expect(sent().ops[0].patch.audioEffects).toEqual([]);
  });

  it('says why when it could not be saved', async () => {
    fetchMock.mockResolvedValue(answer({ error: { code: 'x', message: 'it moved on' } }, 409));
    const onchange = vi.fn();
    const el = open([], onchange);

    box(el).click();
    await vi.advanceTimersByTimeAsync(0);

    expect(el.querySelector('[role="alert"]')).not.toBeNull();
    expect(box(el).checked).toBe(false);
    expect(onchange).not.toHaveBeenCalled();
  });
});
