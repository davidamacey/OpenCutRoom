/**
 * The image's own transcriber (E2E_TRANSCRIPT=1), with no other service set up: speech becomes words, a word is cut
 * from the video by its transcript, and the cut is exported as a film. The first run downloads the Whisper model.
 *
 * fixtures/talk.mp4 is the sound of fixtures/talk.m4a (made speech, see live-engine.spec.ts) over a plain picture.
 */
import type { Page } from '@playwright/test';
import { clipDuration, type MediaClip } from '@scarlet/timeline';
import { append, openEditor, saved } from './support/editor';
import { expect, test } from './support/test';

// The model is downloaded once and then read on the processor.
const WORDS_MS = 15 * 60_000;
const RENDER_MS = 5 * 60_000;
// With our own audio engine the speakers come from a job of ours, after the transcript.
const SPEAKERS_MS = 5 * 60_000;

const length = (clips: MediaClip[]) => clips.reduce((sum, clip) => sum + clipDuration(clip), 0);

// A speaker is named on each word: one stretch of speech may hold two voices.
interface Transcript {
  segments: { words?: { speaker?: string }[] }[];
}

async function taskState(page: Page, id: string): Promise<string> {
  const read = await page.request.get(`/engine/api/tasks/${id}?events=none`);
  return ((await read.json()) as { task: { state: string } }).task.state;
}

test('a new install transcribes, cuts by a word and exports', async ({ page, project }) => {
  test.setTimeout(2 * (WORDS_MS + SPEAKERS_MS) + RENDER_MS);
  const read = await page.request.get('/engine/api/settings');
  const { transcriptionAvailable } = (await read.json()) as { transcriptionAvailable?: boolean };
  expect(transcriptionAvailable, 'the engine has a transcriber').toBe(true);
  await project.upload('talk.mp4');
  const [talk] = await project.media();
  await openEditor(page, project);
  await append(page, project, 'talk.mp4');
  const started = await page.request.post(`/engine/api/media/${talk.id}/transcribe`, { data: {} });
  await expect(started).toBeOK();
  const { task } = (await started.json()) as { task: { id: string } };

  await page.getByRole('tab', { name: 'Transcript', exact: true }).click();
  const words = page.getByRole('textbox', { name: 'Transcript words' });
  await expect(words).toContainText(/wooden bridge/i, { timeout: WORDS_MS });

  // The words come first; word times, and the built-in transcriber's speakers, follow in the same task.
  await expect
    .poll(async () => taskState(page, task.id), { timeout: WORDS_MS })
    .not.toMatch(/queued|claimed|running/);
  expect(await taskState(page, task.id)).toBe('done');
  const url = `/engine/api/projects/${project.id}/media/${talk.id}/transcript?granularity=word`;
  const voices = async () => {
    const { segments } = (await (await page.request.get(url)).json()) as Transcript;
    return new Set(segments.flatMap((s) => (s.words ?? []).map((w) => w.speaker)).filter(Boolean))
      .size;
  };
  // Two voices read the recording in turn.
  await expect.poll(voices, { timeout: SPEAKERS_MS }).toBeGreaterThan(1);

  // The same file again: the engine reads it anew and links a new transcript.
  const view = page.getByRole('combobox', { name: 'Words of' });
  await view.selectOption({ label: 'talk.mp4' });
  const again = page.getByRole('button', { name: 'Transcribe again' });
  await expect(again).toBeVisible({ timeout: WORDS_MS });
  const first = (await project.media())[0].transcriptId;
  await again.click();
  await expect
    .poll(async () => (await project.media())[0].transcriptId, { timeout: WORDS_MS })
    .not.toBe(first);
  await expect(words).toContainText(/wooden bridge/i);
  await expect.poll(voices, { timeout: SPEAKERS_MS }).toBeGreaterThan(1);
  await view.selectOption({ label: 'The video' });

  const before = length(await project.clips('V1'));
  await words.locator('[data-w="10"]').click();
  await page
    .getByRole('toolbar', { name: 'Chosen words' })
    .getByRole('button', { name: 'Cut', exact: true })
    .click();
  await expect.poll(async () => length(await project.clips('V1'))).toBeLessThan(before);
  await saved(page);

  await page.goto(`${project.path}/export`);
  const film = page.getByRole('region', { name: 'Film (MP4)' });
  await film.getByRole('button', { name: 'Export film' }).click();
  await expect(film.getByText(/^Saved .+ in the films folder\.$/)).toBeVisible({
    timeout: RENDER_MS,
  });
});
