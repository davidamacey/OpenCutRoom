/**
 * With a real model and the built-in transcriber (E2E_ASSISTANT=1 and E2E_TRANSCRIPT=1): requests that go by what is
 * said in the footage, checked on the saved timeline.
 */
import { ANSWER_MS, askAndWait, transcribed } from './support/assistant';
import { openEditor } from './support/editor';
import { expect, test } from './support/test';

const TRANSCRIPT_MS = 20 * 60_000;

test.describe.configure({ timeout: TRANSCRIPT_MS + 2 * ANSWER_MS });

test('a sentence is cut by what is said, and the rest is captioned', async ({ page, project }) => {
  await project.upload('talk.mp4');
  await transcribed(page, project, TRANSCRIPT_MS);
  await openEditor(page, project);
  await askAndWait(page, project, 'Put talk.mp4 on the timeline without its first sentence.');
  const [first] = await project.clips('V1');
  expect(first!.sourceIn).toBeGreaterThan(1);

  await askAndWait(page, project, 'Add captions.');
  const captions = (await project.timeline()).tracks
    .filter((track) => track.kind === 'caption')
    .flatMap((track) => track.clips);
  expect(captions.length).toBeGreaterThan(0);
});
