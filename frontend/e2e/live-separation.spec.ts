/**
 * With the OpenTranscribe engine and a separation model of its own licence (E2E_SEPARATION=1; sam-audio-small and
 * t5-base-encoder, beside the models for transcripts): the voices of a noisy recording are kept alone, then taken out,
 * and the transcript says which file has them. fixtures/talk.m4a is described in live-engine.spec.ts.
 */
import { append, clipBlock, openEditor, openReview, panel } from './support/editor';
import { expect, test } from './support/test';

// A model loads on first use.
const ENGINE_MS = 5 * 60_000;

interface Transcript {
  segments: { words?: unknown[] }[];
}

test.describe.configure({ timeout: 4 * ENGINE_MS });

test('the voices are taken out of a clip, or kept alone', async ({ page, project }) => {
  await project.upload('talk.m4a');
  await openEditor(page, project);
  await append(page, project, 'talk.m4a', 'A1');
  await clipBlock(page, await project.clip('A1')).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Sound', exact: true }).click();
  await inspector.getByLabel('One sound, in English').fill('people talking');
  // The engine draws a seed for each run unless one is sent, and the page sends none.
  await page.route('**/audio/separate', (route) =>
    route.continue({ postData: { ...route.request().postDataJSON(), seed: '7' } })
  );

  const made = async (button: string, suffix: string) => {
    const before = (await project.media()).length;
    await inspector.getByRole('button', { name: button, exact: true }).click();
    await expect
      .poll(async () => (await project.media()).length, { timeout: ENGINE_MS })
      .toBe(before + 1);
    await expect(inspector.getByRole('status')).toContainText('waits in Review');
    const file = (await project.media()).find((m) => m.name.includes(suffix));
    if (!file) throw new Error(`no file is called ${suffix}`);
    return file;
  };
  const voices = await made('Keep only it', 'only people talking');
  const rest = await made('Remove it', 'without people talking');

  // The words are in one of the two files and not in the other.
  const words = async (id: string) => {
    await expect(
      await page.request.post(`/engine/api/media/${id}/transcribe`, { data: {} })
    ).toBeOK();
    const url = `/engine/api/projects/${project.id}/media/${id}/transcript?granularity=word`;
    await expect
      .poll(async () => (await page.request.get(url)).status(), { timeout: ENGINE_MS })
      .toBe(200);
    const { segments } = (await (await page.request.get(url)).json()) as Transcript;
    return segments.flatMap((s) => s.words ?? []).length;
  };
  const spoken = await words(voices.id);
  expect(spoken).toBeGreaterThan(40);
  expect(await words(rest.id)).toBeLessThan(spoken / 5);

  // Nothing is in the cut until it is kept; then the clip plays the new sound.
  const sounds = [voices.id, rest.id];
  expect(sounds).not.toContain((await project.clip('A1')).mediaId);
  await openReview(page);
  await panel(page, 'Review').getByRole('button', { name: 'Keep', exact: true }).first().click();
  await expect.poll(async () => sounds.includes((await project.clip('A1')).mediaId)).toBe(true);
});
