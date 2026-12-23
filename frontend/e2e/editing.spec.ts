/** Editing the cut: split, undo and redo, insert, overwrite and delete. */
import type { Page } from '@playwright/test';
import { clipDuration } from '@scarlet/timeline';
import {
  clipBlock,
  closeSource,
  openSource,
  releaseFocus,
  saved,
  seek,
  toolButton,
} from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** Where each clip of V1 starts and how long it is, to the whole second. */
const shape = async (project: Project): Promise<number[][]> =>
  (await project.clips('V1')).map((c) => [Math.round(c.timelineIn), Math.round(clipDuration(c))]);

async function splitAtFour(page: Page, project: Project): Promise<void> {
  await seek(page, 4);
  await toolButton(page, 'Split').click();
  await expect
    .poll(() => shape(project))
    .toEqual([
      [0, 4],
      [4, 4],
    ]);
  await saved(page);
}

test('splits at the playhead, and undo and redo take it back and again', async ({ page, cut }) => {
  await splitAtFour(page, cut);
  await toolButton(page, 'Undo').click();
  await expect.poll(() => shape(cut)).toEqual([[0, 8]]);
  await saved(page);
  await toolButton(page, 'Redo').click();
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);
  await saved(page);

  await releaseFocus(page);
  await page.keyboard.press('Control+z');
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(1);
  await saved(page);
  await page.keyboard.press('Control+Shift+Z');
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);
});

test('insert moves what follows along, and overwrite replaces it', async ({ page, cut }) => {
  await seek(page, 4);
  const monitor = await openSource(page, 'bars.mp4');
  await monitor.getByRole('button', { name: /^Insert/ }).click();
  await expect
    .poll(() => shape(cut))
    .toEqual([
      [0, 4],
      [4, 8],
      [12, 4],
    ]);
  await closeSource(page);
  await saved(page);

  await toolButton(page, 'Undo').click();
  await expect.poll(() => shape(cut)).toEqual([[0, 8]]);
  await saved(page);

  await seek(page, 4);
  await (await openSource(page, 'bars.mp4')).getByRole('button', { name: /^Overwrite/ }).click();
  await expect
    .poll(() => shape(cut))
    .toEqual([
      [0, 4],
      [4, 8],
    ]);
  await closeSource(page);
});

test('Delete leaves a gap, and Ripple delete closes it', async ({ page, cut }) => {
  await splitAtFour(page, cut);
  await clipBlock(page, await cut.clip('V1', 0)).click();
  await toolButton(page, 'Delete').click();
  await expect.poll(() => shape(cut)).toEqual([[4, 4]]);
  await saved(page);
  await toolButton(page, 'Undo').click();
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);
  await saved(page);

  await clipBlock(page, await cut.clip('V1', 0)).click();
  await toolButton(page, 'Ripple delete').click();
  await expect.poll(() => shape(cut)).toEqual([[0, 4]]);
});
