/** Track switches, level and pan, linked sound, and markers. */
import { clipBlock, panel, releaseFocus, saved, seek, toolButton } from './support/editor';
import { expect, test } from './support/test';

test('a locked track takes no edit', async ({ page, cut }) => {
  const lock = panel(page, 'Timeline').getByRole('button', { name: 'Lock V1' });
  await lock.click();
  await expect(lock).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(async () => (await cut.track('V1')).locked).toBe(true);
  await saved(page);

  await clipBlock(page, await cut.clip('V1')).click();
  await page.keyboard.press('Delete');
  await expect(page.getByRole('region', { name: 'Notifications' })).toContainText(
    'V1 is locked: unlock it to edit its clips.'
  );
  expect(await cut.clips('V1')).toHaveLength(1);

  await lock.click();
  await expect.poll(async () => !!(await cut.track('V1')).locked).toBe(false);
});

test('Solo, Mute and Hide are saved on the track', async ({ page, cut }) => {
  for (const [name, field] of [
    ['Solo V1', 'solo'],
    ['Mute V1', 'muted'],
    ['Hide V1', 'hidden'],
  ] as const) {
    const button = panel(page, 'Timeline').getByRole('button', { name, exact: true });
    await button.click();
    await expect(button).toHaveAttribute('aria-pressed', 'true');
    await expect.poll(async () => !!(await cut.track('V1'))[field]).toBe(true);
    await saved(page);
    await button.click();
    await expect.poll(async () => !!(await cut.track('V1'))[field]).toBe(false);
    await saved(page);
  }
});

test('a track has a level and a pan', async ({ page, cut }) => {
  await panel(page, 'Timeline').getByRole('button', { name: 'Level and pan of V1' }).click();
  const mix = page.getByRole('group', { name: 'Level and pan of V1' });
  const gain = async () => (await cut.track('V1')).volume ?? 1;
  const pan = async () => (await cut.track('V1')).pan ?? 0;

  await mix.getByRole('textbox', { name: 'Level in dB' }).fill('-6');
  await mix.getByRole('textbox', { name: 'Level in dB' }).press('Enter');
  await expect.poll(gain).toBeCloseTo(0.501, 2);
  await mix.getByRole('slider', { name: /^Pan/ }).fill('0.5');
  await expect.poll(pan).toBeCloseTo(0.5, 2);
  await mix.getByRole('button', { name: 'Centre' }).click();
  await expect.poll(pan).toBe(0);
  await mix.getByRole('button', { name: '0 dB' }).click();
  await expect.poll(gain).toBe(1);
});

test('detaches the sound to its own track, unlinks it and links it again', async ({
  page,
  cut,
}) => {
  const links = async () =>
    [...(await cut.clips('V1')), ...(await cut.clips('A1'))].map((c) => !!c.link);
  const menu = page.getByRole('menu', { name: 'Clip' });

  await clipBlock(page, await cut.clip('V1')).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Detach sound to its own track' }).click();
  await expect.poll(links).toEqual([true, true]);
  expect((await cut.clip('V1')).volume).toBe(0);
  await saved(page);
  await expect(clipBlock(page, await cut.clip('A1'))).toHaveAccessibleName(/, linked/);

  await clipBlock(page, await cut.clip('V1')).click({ button: 'right' });
  await menu.getByRole('menuitem', { name: 'Unlink' }).click();
  await expect.poll(links).toEqual([false, false]);
  await saved(page);

  // Unlinked, though still in sync: a click takes the picture alone, as in Final Cut.
  await page.keyboard.press('Escape');
  await clipBlock(page, await cut.clip('V1')).click();
  await expect(clipBlock(page, await cut.clip('V1'))).toHaveAttribute('aria-pressed', 'true');
  await expect(clipBlock(page, await cut.clip('A1'))).toHaveAttribute('aria-pressed', 'false');
  await clipBlock(page, await cut.clip('A1')).click({ modifiers: ['Shift'] });
  await expect(clipBlock(page, await cut.clip('A1'))).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Control+l');
  await expect.poll(links).toEqual([true, true]);
});

test('adds, renames and removes a marker', async ({ page, cut }) => {
  const markers = async () =>
    (await cut.timeline()).markers.map((m) => [Math.round(m.time), m.kind, m.text]);
  await seek(page, 2);
  await releaseFocus(page);
  await toolButton(page, 'Markers').click();
  const dialog = page.getByRole('dialog', { name: 'Markers' });
  await dialog.locator('form select').selectOption('chapter');
  await dialog.getByLabel('Text', { exact: true }).fill('Opening');
  await dialog.getByRole('button', { name: 'Add marker here' }).click();
  await expect.poll(markers).toEqual([[2, 'chapter', 'Opening']]);

  const text = dialog.getByRole('textbox', { name: /^Text of the marker at / });
  await text.fill('Intro');
  await text.press('Enter');
  await expect.poll(markers).toEqual([[2, 'chapter', 'Intro']]);
  await page.keyboard.press('Escape');
  await expect(
    panel(page, 'Timeline').getByRole('button', { name: /^Chapter marker at .*Intro/ })
  ).toBeVisible();

  await toolButton(page, 'Markers').click();
  await dialog.getByRole('button', { name: /^Remove the marker at / }).click();
  await expect.poll(markers).toEqual([]);
  await expect(dialog.getByText('No markers yet.')).toBeVisible();
});

test('the track headers stay beside their lanes when the timeline scrolls', async ({
  page,
  cut: _cut,
}) => {
  // So short a window that the lanes do not all fit.
  await page.setViewportSize({ width: 1440, height: 560 });
  const timeline = panel(page, 'Timeline');
  const lane = timeline.getByRole('group', { name: 'A1', exact: true });
  const header = timeline.getByRole('button', { name: 'Lock A1' });
  const offset = async () => (await header.boundingBox())!.y - (await lane.boundingBox())!.y;
  const before = await offset();
  const top = async () => (await lane.boundingBox())!.y;

  // The wheel over the lanes, then over the headers.
  const start = await top();
  await lane.hover({ position: { x: 300, y: 2 } });
  await page.mouse.wheel(0, 400);
  await expect.poll(top).toBeLessThan(start);
  await expect.poll(offset).toBeCloseTo(before, 0);
  await header.hover();
  await page.mouse.wheel(0, -400);
  await expect.poll(top).toBeCloseTo(start, 0);
  await expect.poll(offset).toBeCloseTo(before, 0);
});
