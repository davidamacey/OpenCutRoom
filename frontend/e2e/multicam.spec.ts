/**
 * The camera viewer on a timeline laid out as the multicam sync lays it (the sync itself is the assistant's): a number
 * and a click cut the picture and leave the sound alone.
 */
import type { Page } from '@playwright/test';
import { buildMulticamTimeline, clipDuration } from '@scarlet/timeline';
import { openEditor, saved, seek } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** Two copies of the clip as two cameras that started together. */
async function syncedCameras(page: Page, project: Project): Promise<string[]> {
  await project.upload('bars.mp4');
  await project.upload('bars.mp4');
  const cameras = (await project.media()).map((m) => ({
    mediaId: m.id,
    duration: m.duration!,
    offset: 0,
  }));
  const before = await project.timeline();
  const ops = buildMulticamTimeline(project.id, cameras).timeline.tracks.flatMap<object>((track) =>
    before.tracks.some((t) => t.id === track.id)
      ? track.clips.map((clip) => ({ op: 'addClip', trackId: track.id, clip }))
      : [{ op: 'addTrack', track }]
  );
  await expect(
    await page.request.post(`/engine/api/projects/${project.id}/changes?summary=true`, {
      data: { fromVersion: before.version, ops, description: 'Synced', autoApprove: true },
    })
  ).toBeOK();
  return cameras.map((c) => c.mediaId);
}

/** V1 as [camera, start, length], to the whole second. */
const program = async (project: Project) =>
  (await project.clips('V1')).map((c) => [
    c.mediaId,
    Math.round(c.timelineIn),
    Math.round(clipDuration(c)),
  ]);

test('cuts between synced cameras by number and by click', async ({ page, project }) => {
  const [first, second] = await syncedCameras(page, project);
  const length = Math.round((await project.media())[0]!.duration!);
  const sound = await project.clips('A1');
  await openEditor(page, project);
  await page.getByRole('tab', { name: 'Cameras' }).click();
  const viewer = page.getByRole('region', { name: 'Cameras', exact: true });
  const cameras = viewer.getByRole('button', { name: /^Cut to / });
  await expect(cameras).toHaveCount(2);

  await seek(page, 2);
  await page.keyboard.press('2');
  await expect
    .poll(() => program(project))
    .toEqual([
      [first, 0, 2],
      [second, 2, length - 2],
    ]);
  await saved(page);
  await expect(cameras.nth(1)).toHaveAttribute('aria-pressed', 'true');

  await seek(page, 4);
  await cameras.nth(0).click();
  await expect
    .poll(() => program(project))
    .toEqual([
      [first, 0, 2],
      [second, 2, 2],
      [first, 4, length - 4],
    ]);
  await saved(page);
  expect(await project.clips('A1')).toEqual(sound);
});
