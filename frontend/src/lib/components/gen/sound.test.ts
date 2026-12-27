// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { asset, media, timeline, track } from '#lib/timeline/testFixtures.js';
import AssetsPanel from './AssetsPanel.svelte';
import GenerateForm from './GenerateForm.svelte';
import QueueList from './QueueList.svelte';

const fake = vi.hoisted(() => ({
  genModels: vi.fn(),
  placeSound: vi.fn(),
  musicBeats: vi.fn(),
  media: vi.fn(),
  session: {} as Record<string, unknown>,
}));
vi.mock('#lib/gen/api.js', () => ({ genModels: fake.genModels, placeSound: fake.placeSound }));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => fake.session }));
vi.mock('#lib/engine/client.js', () => ({
  engine: {
    musicBeats: fake.musicBeats,
    media: fake.media,
    mediaFileUrl: (id: string) => `/file/${id}`,
    frameUrl: (id: string) => `/frame/${id}`,
  },
  engineError: String,
}));
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: { subscribe: () => () => {}, on: () => () => {} },
}));

const ace = {
  id: 'ace',
  name: 'ACE-Step',
  kind: 'sound',
  capabilities: ['music'],
  available: true,
  reason: null,
  sizes: [],
  licence: { id: 'Home-1.0', url: 'https://x.org/l', home_use_only: true },
  limits: {
    min_seconds: 10,
    max_seconds: 600,
    max_count: 4,
    bpm: { min: 30, max: 300 },
    accepts: ['bpm'],
  },
};

const answer = (items: object[]) => ({
  available: true,
  configured: true,
  reason: null,
  items,
  next_cursor: null,
  chat_model: null,
});

beforeEach(() => {
  vi.clearAllMocks();
  fake.session = {
    projectId: 'p1',
    project: { branch: 'main', media: [asset('m1', 100, 'audio')] },
    timeline: timeline([
      track('v1', 'video', [media('v', 0, 0, 42)]),
      track('a1', 'audio', [media('song', 0, 0, 30)]),
    ]),
    selectedClipIds: [],
    playhead: 12,
  };
  fake.musicBeats.mockResolvedValue({ tempo: { bpm: 96, confidence: 0.9, alternatives: [] } });
});

const click = (el: Element, name: string) => {
  const found = [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === name);
  expect(found, `a button ${name}`).toBeDefined();
  found!.click();
  flushSync();
};

async function soundTab(items: object[]) {
  fake.genModels.mockResolvedValue(answer(items));
  const submit = vi.fn().mockResolvedValue(true);
  const el = mountUi(GenerateForm as never, { queue: { submit } });
  await vi.waitFor(() => expect(el.querySelector('form')).not.toBeNull());
  click(el, 'Sound');
  return { el, submit };
}

const field = (el: Element, label: string) => {
  const found = [...el.querySelectorAll('label')].find((l) =>
    l.textContent?.trim().startsWith(label)
  );
  return el.querySelector<HTMLInputElement>(`#${found?.htmlFor}`)!;
};

describe('the Sound tab', () => {
  it("fills in the cut's length and beat, and sends them", async () => {
    const { el, submit } = await soundTab([ace]);
    await vi.waitFor(() => expect(field(el, 'Tempo').value).toBe('96'));
    expect(field(el, 'Length').value).toBe('42');
    const prompt = el.querySelector('textarea')!;
    prompt.value = 'calm piano';
    prompt.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    click(el, 'Generate');
    await vi.waitFor(() => expect(submit).toHaveBeenCalled());
    expect(submit.mock.calls[0][0]).toEqual({
      params: {
        sound: 'music',
        prompt: 'calm piano',
        model: 'ace',
        seconds: 42,
        bpm: 96,
        count: 1,
        branch: 'main',
      },
    });
  });

  it('says a licence is for home use only', async () => {
    const { el } = await soundTab([ace]);
    expect(el.textContent).toContain('Home-1.0');
    expect(el.textContent).toContain('home use only');
  });

  it('shows why a model cannot run', async () => {
    const { el } = await soundTab([{ ...ace, available: false, reason: 'not downloaded' }]);
    expect(el.textContent).toContain('ACE-Step: not downloaded');
    expect(el.querySelector<HTMLButtonElement>('button[type="submit"]')!.disabled).toBe(true);
  });
});

const soundJob = (result: object | null, state = 'succeeded') => ({
  id: 'j1',
  kind: 'gen_sound',
  project: 'p1',
  state,
  progress: 1,
  message: null,
  error: null,
  result,
  created_at: 1,
  updated_at: 1,
});

const made = {
  sound: 'music',
  media_id: 's1',
  items: [
    { media_id: 's1', seconds: 20, take_id: null, loudness_lufs: -14, seed: 7 },
    { media_id: 's2', seconds: 20, take_id: null, loudness_lufs: -15, seed: 8 },
  ],
  change_id: null,
  clip_id: null,
  prompt: 'calm piano',
  model: 'ace',
  revision: 'abc',
  licence: { id: 'Home-1.0', url: null, home_use_only: true },
};

function queueOf(job: object) {
  return mountUi(QueueList as never, {
    queue: { jobs: [job], error: null, request: () => undefined },
  });
}

describe('a finished sound', () => {
  it('can be heard, with its model, licence and measured tempo', async () => {
    const el = queueOf(soundJob(made));
    expect([...el.querySelectorAll('audio')].map((a) => a.getAttribute('src'))).toEqual([
      '/file/s1',
      '/file/s2',
    ]);
    expect(el.textContent).toContain('ace');
    expect(el.textContent).toContain('home use only');
    await vi.waitFor(() => expect(el.textContent).toContain('96 BPM measured'));
  });

  it('makes one proposal when added, however often it is pressed', async () => {
    fake.placeSound.mockResolvedValue({ change_id: 'c1', clip_id: 'k1' });
    const el = queueOf(soundJob({ ...made, items: [made.items[0]] }));
    const add = [...el.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Add to the cut')
    )!;
    add.click();
    add.click();
    await vi.waitFor(() => expect(el.textContent).toContain('Waits in Review'));
    add.click();
    expect(fake.placeSound.mock.calls).toEqual([
      ['p1', { media_id: 's1', sound: 'music', at: 12, branch: 'main' }],
    ]);
  });

  it('is not called a picture while it is made', () => {
    const el = queueOf(soundJob(null, 'running'));
    expect(el.textContent).toContain('A sound');
    expect(el.textContent).not.toContain('A picture');
  });
});

describe('a generated sound in the files', () => {
  it('has a player, not a frame', async () => {
    fake.media.mockResolvedValue({
      media: [{ ...asset('s1', 20, 'audio'), provenance: { name: 'OpenCutRoom generate' } }],
    });
    const el = mountUi(AssetsPanel as never);
    await vi.waitFor(() => expect(el.querySelector('li')).not.toBeNull());
    expect(el.querySelector('img')).toBeNull();
    expect(el.querySelector('audio')!.getAttribute('src')).toBe('/file/s1');
  });
});
