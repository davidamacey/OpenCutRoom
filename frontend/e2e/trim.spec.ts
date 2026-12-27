/** The five drag tools, each on real handles. The clip is 8 s, cut into pieces first. */
import type { Page } from '@playwright/test';
import { clipDuration } from '@scarlet/timeline';
import { clipBlock, drag, panel, saved, seek, snapOff, toolButton } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** Each clip of V1 as [start on the timeline, length, start in the file], to the whole second. */
const shape = async (project: Project): Promise<number[][]> =>
  (await project.clips('V1')).map((c) => [
    Math.round(c.timelineIn),
    Math.round(clipDuration(c)),
    Math.round(c.sourceIn),
  ]);

/** Split the clip at these seconds, snapping off, and pick a drag tool. */
async function prepare(page: Page, project: Project, tool: string, ...at: number[]): Promise<void> {
  for (const [i, second] of at.entries()) {
    await seek(page, second);
    await toolButton(page, 'Split').click();
    await expect.poll(async () => (await project.clips('V1')).length).toBe(i + 2);
    await saved(page);
  }
  await snapOff(page);
  // The playhead out of the way of what is dragged.
  await seek(page, 0);
  const radio = panel(page, 'Timeline').getByRole('radio', { name: tool, exact: true });
  await radio.click();
  await expect(radio).toBeChecked();
}

test('Select trims one edge and leaves the rest where it is', async ({ page, cut }) => {
  await prepare(page, cut, 'Select', 4);
  await drag(page, await cut.clip('V1', 1), 'tail', -1);
  await expect
    .poll(() => shape(cut))
    .toEqual([
      [0, 4, 0],
      [4, 3, 4],
    ]);
});

test('Ripple trims a clip and closes up after it', async ({ page, cut }) => {
  await prepare(page, cut, 'Ripple', 4);
  await drag(page, await cut.clip('V1', 0), 'tail', -1);
  await expect
    .poll(() => shape(cut))
    .toEqual([
      [0, 3, 0],
      [3, 4, 4],
    ]);
});

test('Roll moves the cut between two clips', async ({ page, cut }) => {
  await prepare(page, cut, 'Roll', 4);
  await drag(page, await cut.clip('V1', 0), 'tail', -1);
  await expect
    .poll(() => shape(cut))
    .toEqual([
      [0, 3, 0],
      [3, 5, 3],
    ]);
});

test('Slip changes what a clip shows and not where it is', async ({ page, cut }) => {
  await prepare(page, cut, 'Slip', 2, 4);
  await drag(page, await cut.clip('V1', 1), 'body', 1);
  await expect
    .poll(async () => Math.abs((await cut.clip('V1', 1)).sourceIn - 2))
    .toBeGreaterThan(0.5);
  const middle = (await shape(cut))[1];
  expect(middle.slice(0, 2)).toEqual([2, 2]);
});

test('Slide moves a clip and trims its neighbours', async ({ page, cut }) => {
  await prepare(page, cut, 'Slide', 2, 4);
  await drag(page, await cut.clip('V1', 1), 'body', 1);
  await expect
    .poll(() => shape(cut))
    .toEqual([
      [0, 3, 0],
      [3, 2, 2],
      [5, 3, 5],
    ]);
});

test('a roll shows both sides of the cut while it is dragged', async ({ page, cut }) => {
  await prepare(page, cut, 'Roll', 4);
  const clip = await cut.clip('V1', 0);
  const handle = await clipBlock(page, clip).locator('[data-edge="tail"]').boundingBox();
  if (!handle) throw new Error('the clip is not on screen');
  await page.mouse.move(handle.x + handle.width / 2, handle.y + handle.height / 2);
  await page.mouse.down();
  await page.mouse.move(handle.x - 20, handle.y + handle.height / 2, { steps: 4 });
  const view = page.getByTestId('trim-view');
  await expect(view.getByRole('img', { name: 'Last frame out' })).toBeVisible();
  await expect(view.getByRole('img', { name: 'First frame in' })).toBeVisible();
  await page.mouse.up();
  await expect(view).toBeHidden();
});
