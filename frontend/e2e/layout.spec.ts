/** The editor fills a desktop window without scrolling, and nothing scrolls sideways on a phone. */
import type { Locator, Page } from '@playwright/test';
import { panel } from './support/editor';
import { expect, test } from './support/test';

const height = async (locator: Locator): Promise<number> =>
  (await locator.boundingBox())?.height ?? 0;

const overflow = (page: Page, side: 'Width' | 'Height'): Promise<number> =>
  page.evaluate(
    (s) => document.documentElement[`scroll${s}`] - document.documentElement[`client${s}`],
    side
  );

test('at 1440x900 the picture and the timeline get real room, and the page does not scroll', async ({
  page,
  cut,
}) => {
  await expect(page).toHaveURL(cut.path);
  const video = page.getByLabel('The cut');
  const timeline = panel(page, 'Timeline');
  await expect.poll(() => height(video)).toBeGreaterThan(200);
  expect(await height(timeline)).toBeGreaterThan(300);
  expect(await overflow(page, 'Height')).toBeLessThanOrEqual(0);

  for (const size of [
    { width: 1280, height: 800 },
    { width: 1920, height: 1080 },
  ]) {
    await page.setViewportSize(size);
    await expect.poll(() => height(video)).toBeGreaterThan(150);
    expect(await overflow(page, 'Height')).toBeLessThanOrEqual(0);
  }

  // The bar between the panels gives the timeline more room from the keyboard.
  await page.setViewportSize({ width: 1440, height: 900 });
  const was = await height(timeline);
  await page.getByRole('separator', { name: 'Resize the timeline' }).focus();
  await page.keyboard.press('ArrowUp');
  await expect.poll(() => height(timeline)).toBeGreaterThan(was);
});

test('at 390x844 the timeline toolbar keeps to two rows with every control in reach', async ({
  page,
  cut,
}) => {
  await expect(page).toHaveURL(cut.path);
  const toolbar = page.getByRole('toolbar', { name: 'Timeline tools' });
  // At 1440x900 everything shows at once: nothing is scrolled out of the row.
  expect(await toolbar.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);

  await page.setViewportSize({ width: 390, height: 844 });
  await page.reload();
  // Two rows of 44 px controls, with their gap and the padding.
  await expect.poll(() => height(toolbar)).toBeLessThanOrEqual(2 * 44 + 16);
  // The first track is on the first screen.
  expect((await page.locator('[data-lane]').first().boundingBox())!.y).toBeLessThan(844);
  const controls = await toolbar.locator('button, a, label').all();
  expect(controls.length).toBeGreaterThan(20);
  for (const control of controls) {
    const name = (await control.getAttribute('aria-label')) ?? (await control.innerText());
    await control.scrollIntoViewIfNeeded();
    const box = (await control.boundingBox())!;
    expect(Math.round(box.height), name).toBeGreaterThanOrEqual(44);
    expect(Math.round(box.width), name).toBeGreaterThanOrEqual(44);
    expect(box.x, name).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width, name).toBeLessThanOrEqual(390);
  }
  await expect.poll(() => overflow(page, 'Width')).toBeLessThanOrEqual(0);
});

test('no page scrolls sideways at a phone width of 430 px', async ({ page, cut }) => {
  // Narrowed after the clip is placed, so the fixture works in the desktop layout.
  await page.setViewportSize({ width: 430, height: 930 });
  await page.reload();
  // Review is behind its side tab, so it is in the page but not shown.
  for (const name of ['Player', 'Review', 'Media', 'Timeline', 'Assistant']) {
    await expect(
      page.getByRole('region', { name, exact: true, includeHidden: true })
    ).toBeAttached();
  }
  await expect
    .poll(() => overflow(page, 'Width'), { message: 'the editor' })
    .toBeLessThanOrEqual(0);

  const pages = [
    ['/', page.getByRole('article').first()],
    [`${cut.path}/export`, page.getByRole('region', { name: 'Download a file' })],
    [`${cut.path}/generate`, page.getByRole('region', { name: 'Queue' })],
    ['/settings', page.getByRole('heading', { level: 2, name: 'Open WebUI tools' })],
  ] as const;
  for (const [address, ready] of pages) {
    await page.goto(address);
    await expect(ready).toBeVisible();
    await expect.poll(() => overflow(page, 'Width'), { message: address }).toBeLessThanOrEqual(0);
  }
});
