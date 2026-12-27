/**
 * The monitors as an editor drives them: the programme shows a picture parked and plays on Space, and the source
 * monitor takes the same keys, marks in and out at the frame showing, and places that stretch.
 */
import type { Page } from '@playwright/test';
import { lane, openSource, panel, releaseFocus, seek } from './support/editor';
import { expect, test } from './support/test';

const PLAY_START_MS = 30_000;

const cutTime = (page: Page): Promise<number> =>
  page.getByLabel('The cut').evaluate((video) => (video as HTMLVideoElement).currentTime);

const sourceTime = (page: Page): Promise<number> =>
  panel(page, 'Player')
    .locator('video[controls]')
    .evaluate((video) => (video as HTMLVideoElement).currentTime);

test('the programme shows the frame under the playhead parked, and plays on Space', async ({
  page,
  cut,
}, testInfo) => {
  await expect(lane(page, 'V1')).toBeVisible();
  await seek(page, 2);
  const monitor = panel(page, 'Player');
  // Parked: the stream's own frame or the engine's still of that frame, never a black box.
  await expect
    .poll(
      async () =>
        (await monitor.getByTestId('monitor-still').count()) > 0 ||
        (await page
          .getByLabel('The cut')
          .evaluate((video) => (video as HTMLVideoElement).readyState >= 2)),
      { timeout: PLAY_START_MS }
    )
    .toBe(true);
  const started = Date.now();
  await page.keyboard.press(' ');
  await expect.poll(() => cutTime(page), { timeout: PLAY_START_MS }).toBeGreaterThan(2.2);
  testInfo.annotations.push({
    type: 'time to a moving picture',
    description: `${Date.now() - started} ms`,
  });
  await page.keyboard.press('k');
  await expect(
    monitor.getByRole('status').filter({ hasText: 'Rendering the preview' })
  ).toHaveCount(0);
  expect(await cut.clips('V1')).toHaveLength(1);
});

test('the source monitor plays on Space, shuttles on J, K and L, and steps by frames', async ({
  page,
  cut,
}) => {
  await expect(lane(page, 'V1')).toBeVisible();
  const programme = await cutTime(page);
  await openSource(page, 'bars.mp4');
  await releaseFocus(page);
  const monitor = panel(page, 'Player');
  await page.keyboard.press(' ');
  await expect.poll(() => sourceTime(page), { timeout: PLAY_START_MS }).toBeGreaterThan(0.3);
  await page.keyboard.press('l');
  await expect(monitor.getByText('2x', { exact: true })).toBeVisible();
  await page.keyboard.press('k');
  await expect(monitor.getByText('2x', { exact: true })).toHaveCount(0);
  await page.keyboard.press('Home');
  await expect.poll(() => sourceTime(page)).toBe(0);
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => sourceTime(page)).toBeCloseTo(1 / 30, 3);
  await page.keyboard.press('Shift+ArrowRight');
  await expect.poll(() => sourceTime(page)).toBeCloseTo(1 + 1 / 30, 3);
  // The programme stays where it was while the source is open.
  expect(await cutTime(page)).toBe(programme);
  expect(await cut.clips('V1')).toHaveLength(1);
});

test('I and O mark the frames showing on the source, and Insert places that stretch', async ({
  page,
  cut,
}) => {
  await expect(lane(page, 'V1')).toBeVisible();
  await seek(page, 0);
  await openSource(page, 'bars.mp4');
  await releaseFocus(page);
  await page.keyboard.press('Home');
  for (let i = 0; i < 2; i++) await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('i');
  for (let i = 0; i < 3; i++) await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('o');
  await expect(panel(page, 'Player').getByRole('status').filter({ hasText: ' to ' })).toHaveText(
    '00:00:02:00 to 00:00:05:00'
  );
  await page.keyboard.press(',');
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);
  const [placed, pushed] = await cut.clips('V1');
  expect(placed).toMatchObject({ timelineIn: 0, sourceIn: 2, sourceOut: 5 });
  expect(pushed!.timelineIn).toBeCloseTo(3, 3);
  // The playhead follows to the end of what was placed, ready for the next shot.
  await expect(panel(page, 'Player').getByText('00:00:03:00', { exact: true })).toBeVisible();
});

test('the programme fills its column, and the source sits beside it on a wide window', async ({
  page,
  cut,
}) => {
  await expect(lane(page, 'V1')).toBeVisible();
  const programme = page.getByLabel('The cut');
  await expect.poll(async () => (await programme.boundingBox())!.height).toBeGreaterThan(360);

  await openSource(page, 'bars.mp4');
  const source = page.getByTestId('source-monitor');
  // Narrower than 1600 px: the source lies over the programme.
  expect((await source.boundingBox())!.x).toBeCloseTo((await programme.boundingBox())!.x, 0);

  await page.setViewportSize({ width: 1920, height: 1080 });
  await expect
    .poll(async () => {
      const left = (await source.boundingBox())!;
      return left.x + left.width - (await programme.boundingBox())!.x;
    })
    .toBeLessThanOrEqual(1);
  await expect(source).toHaveAttribute('data-active', 'true');
  await panel(page, 'Player').getByRole('button', { name: 'Forward one frame' }).click();
  await expect(source).toHaveAttribute('data-active', 'false');
  expect(await cut.clips('V1')).toHaveLength(1);
});
