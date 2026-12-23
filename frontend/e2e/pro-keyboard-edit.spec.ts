/**
 * A keyboard trim pass as an editor makes it: blade, ripple trims to the playhead, a marker, ripple delete, and undo
 * all the way back to where it started.
 */
import { clipBlock, panel, releaseFocus, saved, seek } from './support/editor';
import { expect, test } from './support/test';

test('blade, W, Q, M and Shift+Delete, then undo takes every step back', async ({ page, cut }) => {
  const original = await cut.clips('V1');
  const end = async () =>
    (await cut.clips('V1')).reduce(
      (last, c) => Math.max(last, c.timelineIn + (c.sourceOut - c.sourceIn)),
      0
    );
  await seek(page, 4);
  await page.keyboard.press('c');
  await saved(page);
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);

  // Ripple trim the end of the first clip back to 2 s: what follows moves up 2 s.
  await clipBlock(page, (await cut.clips('V1'))[0]!).click();
  await seek(page, 2);
  await page.keyboard.press('w');
  await saved(page);
  await expect.poll(end).toBeCloseTo(6, 2);

  // Ripple trim the head of the second clip, which now starts at 2 s, to 3 s.
  await clipBlock(page, (await cut.clips('V1'))[1]!).click();
  await seek(page, 3);
  await page.keyboard.press('q');
  await saved(page);
  await expect.poll(end).toBeCloseTo(5, 2);

  await releaseFocus(page);
  await page.keyboard.press('m');
  await saved(page);
  await expect.poll(async () => (await cut.timeline()).markers?.length ?? 0).toBe(1);

  await clipBlock(page, (await cut.clips('V1'))[1]!).click();
  await page.keyboard.press('Shift+Delete');
  await saved(page);
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(1);
  await expect.poll(end).toBeCloseTo(2, 2);

  await releaseFocus(page);
  for (let i = 0; i < 5; i++) {
    await page.keyboard.press('Control+z');
    await saved(page);
  }
  await expect
    .poll(async () => (await cut.clips('V1')).map((c) => [c.timelineIn, c.sourceIn, c.sourceOut]))
    .toEqual(original.map((c) => [c.timelineIn, c.sourceIn, c.sourceOut]));
  await expect.poll(async () => (await cut.timeline()).markers?.length ?? 0).toBe(0);
});

test('Up and Down go to the edits, a typed timecode moves the playhead, and B cuts', async ({
  page,
  cut,
}) => {
  const now = panel(page, 'Player').locator('p.font-mono span').first();
  await seek(page, 0);
  await page.keyboard.press('ArrowDown');
  await expect(now).toHaveText('00:00:08:00');
  await page.keyboard.press('ArrowUp');
  await expect(now).toHaveText('00:00:00:00');
  await page.keyboard.press('=');
  const entry = page.getByRole('textbox', { name: 'Go to timecode' });
  await entry.fill('+4:00');
  await entry.press('Enter');
  await expect(now).toHaveText('00:00:04:00');

  await page.keyboard.press('b');
  const box = (await clipBlock(page, await cut.clip('V1')).boundingBox())!;
  await page.mouse.click(box.x + box.width / 4, box.y + box.height / 2);
  await saved(page);
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);
  await releaseFocus(page);
  await page.keyboard.press('a');
});
