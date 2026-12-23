/**
 * Clicking in the timeline as in Final Cut: anywhere empty moves the playhead and clears the selection, a drag there
 * draws a box that selects clips, the ruler scrubs, skimming follows the mouse, and a click on a clip selects it and
 * moves the playhead to the point clicked; dragging a clip does not.
 */
import type { Locator, Page } from '@playwright/test';
import { clipBlock, lane, panel, releaseFocus, saved, snapOff } from './support/editor';
import { expect, test } from './support/test';

/** Screen x of a time on the timeline, from the 8-second clip that starts at zero. */
async function xAt(clip: Locator, seconds: number): Promise<number> {
  const box = await clip.boundingBox();
  if (!box) throw new Error('the clip is not on screen');
  return box.x + (box.width / 8) * seconds;
}

const playhead = (page: Page) => panel(page, 'Player').locator('p.font-mono span').first();

test('a click on an empty track moves the playhead there and clears the selection', async ({
  page,
  cut,
}) => {
  const clip = clipBlock(page, await cut.clip('V1'));
  await clip.click();
  await expect(clip).toHaveAttribute('aria-pressed', 'true');
  const empty = (await lane(page, 'A2').boundingBox())!;
  await page.mouse.click(await xAt(clip, 5), empty.y + empty.height / 2);
  await expect(playhead(page)).toHaveText('00:00:05:00');
  await expect(clip).toHaveAttribute('aria-pressed', 'false');
});

test('a drag from empty space selects the clips the box covers', async ({ page, cut }) => {
  const clip = clipBlock(page, await cut.clip('V1'));
  const before = await playhead(page).innerText();
  const empty = (await lane(page, 'A2').boundingBox())!;
  const box = (await clip.boundingBox())!;
  await page.mouse.move(await xAt(clip, 6), empty.y + empty.height / 2);
  await page.mouse.down();
  await page.mouse.move(await xAt(clip, 4), box.y + box.height / 2, { steps: 5 });
  await expect(page.getByTestId('marquee')).toBeVisible();
  await page.mouse.up();
  await expect(clip).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('marquee')).toHaveCount(0);
  await expect(playhead(page)).toHaveText(before);
});

test('a drag along the ruler scrubs, and skimming follows the mouse', async ({ page, cut }) => {
  const clip = clipBlock(page, await cut.clip('V1'));
  const ruler = (await panel(page, 'Timeline')
    .getByRole('slider', { name: 'Playhead' })
    .boundingBox())!;
  const y = ruler.y + ruler.height / 2;
  await page.mouse.move(await xAt(clip, 1), y);
  await page.mouse.down();
  await page.mouse.move(await xAt(clip, 6), y, { steps: 5 });
  await page.mouse.up();
  await expect(playhead(page)).toHaveText('00:00:06:00');

  const empty = (await lane(page, 'V2').boundingBox())!;
  await page.mouse.move(await xAt(clip, 2), empty.y + empty.height / 2);
  await expect(playhead(page)).toHaveText('00:00:06:00');
  await releaseFocus(page);
  await page.keyboard.press('s');
  await page.mouse.move(await xAt(clip, 3), empty.y + empty.height / 2);
  await expect(playhead(page)).toHaveText('00:00:03:00');
});

test('a click on a clip selects it and puts the playhead where it was clicked', async ({
  page,
  cut,
}) => {
  const clip = clipBlock(page, await cut.clip('V1'));
  const box = (await clip.boundingBox())!;
  await page.mouse.click(await xAt(clip, 4), box.y + box.height / 2);
  await expect(clip).toHaveAttribute('aria-pressed', 'true');
  await expect(playhead(page)).toHaveText('00:00:04:00');
});

test('dragging a clip moves the clip, not the playhead', async ({ page, cut }) => {
  await snapOff(page);
  const before = await playhead(page).innerText();
  const clip = clipBlock(page, await cut.clip('V1'));
  const box = (await clip.boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(await xAt(clip, 2), y);
  await page.mouse.down();
  await page.mouse.move(await xAt(clip, 3), y, { steps: 5 });
  await page.mouse.move(await xAt(clip, 4), y, { steps: 5 });
  await page.mouse.up();
  await saved(page);
  await expect.poll(async () => (await cut.clip('V1')).timelineIn).toBeGreaterThan(1.5);
  await expect(playhead(page)).toHaveText(before);
});
