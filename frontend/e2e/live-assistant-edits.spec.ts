/**
 * With a real model (E2E_ASSISTANT=1): one small request for each kind of edit, checked on the saved timeline and not
 * on what the assistant says about it. Each request is a run of the cheapest model on offer. The requests that go by
 * what is said are in live-assistant-speech.spec.ts.
 */
import type { Page } from '@playwright/test';
import type { AdjustmentClip, MediaClip, Timeline } from '@scarlet/timeline';
import { ANSWER_MS, askAndWait } from './support/assistant';
import type { Project } from './support/project';
import { expect, test } from './support/test';

test.describe.configure({ timeout: 2 * ANSWER_MS });

/** The media clips of every video track. */
const pictures = (timeline: Timeline): MediaClip[] =>
  timeline.tracks
    .filter((track) => track.kind === 'video')
    .flatMap((track) => track.clips.filter((clip): clip is MediaClip => clip.kind === 'media'));

const seconds = (clip: MediaClip): number => (clip.sourceOut - clip.sourceIn) / (clip.speed ?? 1);

/** The 8 s test clip as two clips of 4 s. */
async function inTwo(cut: Project): Promise<void> {
  const clip = await cut.clip('V1');
  await cut.change([{ op: 'splitClip', clipId: clip.id, at: 4, newClipId: 'second' }]);
}

async function mixes(page: Page, project: Project) {
  const response = await page.request.get(`/engine/api/projects/${project.id}/branches`);
  await expect(response).toBeOK();
  const body = (await response.json()) as {
    branches: { name: string; settings: { width: number; height: number } }[];
  };
  return body.branches;
}

test('clips are grouped into a compound clip and taken apart again', async ({ page, cut }) => {
  await inTwo(cut);
  await askAndWait(page, cut, 'Group the two clips into one compound clip called Opening.');
  expect((await cut.timeline()).compounds?.map((c) => c.name)).toEqual(['Opening']);
  expect(await cut.clips('V1')).toHaveLength(1);

  await askAndWait(page, cut, 'Take that compound clip apart again. Change nothing else.');
  expect(await cut.clips('V1')).toHaveLength(2);
});

test('an adjustment clip with a look is laid over a passage', async ({ page, cut }) => {
  await askAndWait(
    page,
    cut,
    'Add an adjustment clip with a warm film look from 2 to 6 seconds. Change nothing else.'
  );
  const looks = (await cut.timeline()).tracks
    .flatMap((track) => track.clips)
    .filter((clip): clip is AdjustmentClip => clip.kind === 'adjustment');
  expect(looks.map((c) => [Math.round(c.timelineIn), Math.round(c.timelineOut)])).toEqual([[2, 6]]);
  expect(looks[0]!.effects.length).toBeGreaterThan(0);
});

test('a title is put over the start', async ({ page, cut }) => {
  await askAndWait(
    page,
    cut,
    'Add a title that says "Robots" over the first 3 seconds. Change nothing else.'
  );
  const above = (await cut.timeline()).tracks
    .filter((track) => track.name !== 'V1' && track.kind !== 'audio')
    .flatMap((track) => track.clips);
  expect(above.map((clip) => Math.round(clip.timelineIn))).toEqual([0]);
  await expect(cut.clips('V1')).resolves.toHaveLength(1);
});

test('a still is placed at the end and zoomed into', async ({ page, cut }) => {
  await cut.upload('card.png');
  await askAndWait(
    page,
    cut,
    'Put card.png at the end of the video for 3 seconds, with a slow zoom in. Change nothing else.'
  );
  const card = (await cut.media()).find((m) => m.name === 'card.png')!;
  const [still] = pictures(await cut.timeline()).filter((clip) => clip.mediaId === card.id);
  expect(Math.round(still!.timelineIn)).toBe(8);
  expect(Math.round(seconds(still!))).toBe(3);
  const scales = (still!.keyframes ?? []).map((key) => key.transform?.scale ?? 1);
  expect(scales.at(-1)).toBeGreaterThan(scales[0]!);
});

test('a clip is played at twice the speed', async ({ page, cut }) => {
  await askAndWait(page, cut, 'Play the clip at twice the speed. Change nothing else.');
  const clip = await cut.clip('V1');
  expect(clip.speed).toBe(2);
  expect(Math.round(seconds(clip))).toBe(4);
});

test('a vertical version is made as a mix of its own', async ({ page, cut }) => {
  await askAndWait(page, cut, 'Make a vertical 9:16 version. Keep this one as it is.');
  const vertical = (await mixes(page, cut)).filter((m) => m.settings.height > m.settings.width);
  expect(vertical).toHaveLength(1);
  expect((await cut.clip('V1')).transform?.scale ?? 1).toBe(1);
});
