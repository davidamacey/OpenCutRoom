/**
 * With the OpenTranscribe engine (E2E_ENGINE=1), its models for transcripts and speakers, sound events and noise
 * removal installed: a recording of two people becomes words with times, the sound facts name what was measured, and
 * a clip's sound is cleaned into a change to review. What the engine lacks says why.
 *
 * fixtures/talk.m4a is made speech: four lines read in turn by the Kokoro voices af_heart and am_michael (Apache-2.0),
 * with pink noise behind them. fixtures/crowd.m4a is the start of it, then applause and laughter from two public-domain
 * recordings on Wikimedia Commons (File:Sound Effects - Applause after a concert.ogg, File:Laughter.ogg).
 */
import { append, openEditor } from './support/editor';
import { expect, test } from './support/test';

// A model loads on first use.
const ENGINE_MS = 5 * 60_000;

interface Ability {
  name: string;
  ready: boolean;
  reason: string | null;
}
interface Transcript {
  segments: {
    start: number;
    end: number;
    words?: { text: string; start: number; end: number }[];
  }[];
}
interface SoundFacts {
  files: string[];
  items: { kind: string; start: number }[];
  skipped: string[];
  job: { id: string } | null;
  note: string | null;
}
interface Job {
  state: string;
  error?: string | null;
}

test.describe.configure({ timeout: 2 * ENGINE_MS });

test('the engine is found, and every ability is ready or says why not', async ({ page }) => {
  const checked = await page.request.post('/api/settings/check', {
    data: { service: 'transcribe' },
  });
  await expect(checked).toBeOK();
  const { abilities } = (await checked.json()) as { abilities: Ability[] };
  const ready = abilities.filter((a) => a.ready).map((a) => a.name);
  expect(ready).toEqual(expect.arrayContaining(['words', 'speakers', 'clean', 'loudness']));
  for (const ability of abilities.filter((a) => !a.ready)) expect(ability.reason).toBeTruthy();
});

test('two people are heard, word by word', async ({ page, project }) => {
  await project.upload('talk.m4a');
  const [talk] = await project.media();
  await expect(
    await page.request.post(`/engine/api/media/${talk.id}/transcribe`, { data: {} })
  ).toBeOK();
  const url = `/engine/api/projects/${project.id}/media/${talk.id}/transcript?granularity=word`;
  await expect
    .poll(async () => (await page.request.get(url)).status(), { timeout: ENGINE_MS })
    .toBe(200);
  const body = (await (await page.request.get(url)).json()) as Transcript;
  const words = body.segments.flatMap((s) => s.words ?? []);
  const text = words.map((w) => w.text.trim().toLowerCase()).join(' ');
  expect(text).toMatch(/wooden bridge across the creek.*planks with chalk/s);
  let last = 0;
  for (const word of words) {
    expect(word.end).toBeGreaterThan(word.start);
    expect(word.start).toBeGreaterThanOrEqual(last);
    last = word.start;
  }
  expect(last).toBeGreaterThan(25);

  const facts = `/api/projects/${project.id}/sound-facts`;
  const read = async () => (await (await page.request.get(facts)).json()) as SoundFacts;
  await expect.poll(async () => (await read()).job, { timeout: ENGINE_MS }).toBeNull();
  const { files, note } = await read();
  expect(note).toBeNull();
  expect(files).toHaveLength(1);
  expect(files[0]).toMatch(/LUFS/);
  expect(files[0]).toMatch(/S1 .*S2 /);
});

// Only the laughter is asked about: whether the applause before it is named too depends on the engine's version.
test('laughter is heard where it is', async ({ page, project }) => {
  await project.upload('crowd.m4a');
  const facts = `/api/projects/${project.id}/sound-facts`;
  const read = async () => (await (await page.request.get(facts)).json()) as SoundFacts;
  // The first read starts the job that listens.
  await read();
  await expect.poll(async () => (await read()).job, { timeout: ENGINE_MS }).toBeNull();
  const laughs = (await read()).items.filter((i) => i.kind === 'laughter');
  expect(laughs.length).toBeGreaterThan(0);
  // Speech ends at 9 s, applause at 17 s.
  for (const laugh of laughs) expect(laugh.start).toBeGreaterThan(16);
});

test('a clip is cleaned into a change to review', async ({ page, project }) => {
  await project.upload('talk.m4a');
  await openEditor(page, project);
  await append(page, project, 'talk.m4a', 'A1');
  const clip = await project.clip('A1');
  const started = await page.request.post(`/api/projects/${project.id}/audio/clean`, {
    data: { clip_id: clip.id },
  });
  await expect(started).toBeOK();
  const { job } = (await started.json()) as { job: { id: string } };
  const read = async () => (await (await page.request.get(`/api/jobs/${job.id}`)).json()) as Job;
  await expect
    .poll(async () => (await read()).state, { timeout: ENGINE_MS })
    .not.toMatch(/queued|running/);
  const done = await read();
  expect(done.state, done.error ?? '').toBe('succeeded');
  expect(await project.media()).toHaveLength(2);
});
