/**
 * The 360° view set by hand. fixtures/sphere.mp4 is a 4 s panorama, red to the left and blue to the right:
 * ffmpeg -f lavfi -i "color=red:s=640x320:r=25:d=4,drawbox=x=320:w=320:h=320:color=blue:t=fill" -c:v libx264
 * -pix_fmt yuv420p -threads 1 plain.mp4
 * then the `sv3d` box of a monoscopic full sphere added to its `avc1` sample entry, as Scarlet's
 * apps/server/src/inspection.test.ts writes it.
 */
import type { Page } from '@playwright/test';
import {
  append,
  clipBlock,
  inspect,
  openEditor,
  openGroup,
  panel,
  saved,
  seek,
  setNumber,
} from './support/editor';
import { exportFilm, frameAt, HIGH, RENDER_MS, shownFrame, WIDE } from './support/film';
import { expect, test } from './support/test';

/** Which half of the panorama the middle of a frame shows. */
function middle(frame: Buffer): 'red' | 'blue' | 'neither' {
  const at = ((HIGH / 2) * WIDE + WIDE / 2) * 3;
  const [red, , blue] = frame.subarray(at, at + 3);
  if (red! > 180 && blue! < 80) return 'red';
  return blue! > 180 && red! < 80 ? 'blue' : 'neither';
}

const shown = async (page: Page) => middle(await shownFrame(page));

test('turns a 360° view by hand, keys it and exports it', async ({ page, project }, testInfo) => {
  test.setTimeout(RENDER_MS + 3 * 60_000);
  await project.upload('sphere.mp4');
  expect((await project.media())[0]!.projection).toBe('equirectangular');
  await openEditor(page, project);
  await expect(panel(page, 'Media')).toContainText('360°');
  await append(page, project, 'sphere.mp4');
  const view = async () => (await project.clip('V1')).sphericalCamera;

  // Clicking a clip moves the playhead to where it was clicked, so the playhead is placed after.
  await clipBlock(page, await project.clip('V1')).click();
  await seek(page, 1);
  const group = await openGroup(await inspect(page), '360° view');
  const turn = 'Left and right (degrees)';

  await setNumber(group, turn, '-90');
  await expect.poll(async () => (await view())?.yaw).toBe(-90);
  await saved(page);
  await expect.poll(() => shown(page), { timeout: RENDER_MS }).toBe('red');
  await setNumber(group, turn, '90');
  await expect.poll(async () => (await view())?.yaw).toBe(90);
  await saved(page);
  await expect.poll(() => shown(page), { timeout: RENDER_MS }).toBe('blue');

  await group.getByRole('button', { name: 'Add a view key here' }).click();
  await expect.poll(async () => (await view())?.keyframes?.length).toBe(1);
  await saved(page);
  await seek(page, 3);
  await setNumber(group, turn, '-90');
  await expect
    .poll(async () => (await view())?.keyframes?.map((k) => [k.time, k.yaw]))
    .toEqual([
      [1, 90],
      [3, -90],
    ]);
  await saved(page);
  const keys = group.getByRole('list', { name: '360° view keys' });
  await expect(keys.getByRole('listitem')).toHaveCount(2);

  // Before its first key the view holds that key, after its last the last.
  const film = await exportFilm(page, project, testInfo);
  expect(middle(frameAt(film, 0.5))).toBe('blue');
  expect(middle(frameAt(film, 3.5))).toBe('red');
});
