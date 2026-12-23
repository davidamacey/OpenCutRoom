/** Playing the cut: the buttons, Space, J, K and L, and frame steps. */
import type { Page } from '@playwright/test';
import { clipBlock, panel, releaseFocus, seek } from './support/editor';
import { expect, test } from './support/test';

const cutTime = (page: Page): Promise<number> =>
  page.getByLabel('The cut').evaluate((video) => (video as HTMLVideoElement).currentTime);

test('the appended clip plays with Space and stops with K', async ({ page, cut }) => {
  await expect(clipBlock(page, await cut.clip('V1'))).toHaveAccessibleName(
    /^bars\.mp4, 8\.00 seconds/
  );
  const player = panel(page, 'Player');
  await seek(page, 0);
  await page.keyboard.press(' ');
  await expect(player.getByRole('button', { name: 'Pause' })).toBeVisible();
  await expect.poll(() => cutTime(page), { timeout: 60_000 }).toBeGreaterThan(1);
  await page.keyboard.press('k');
  await expect(player.getByRole('button', { name: 'Play' })).toBeVisible();
});

test('J plays backwards, L forwards and faster on the second press', async ({ page, cut }) => {
  const player = panel(page, 'Player');
  await expect(clipBlock(page, await cut.clip('V1'))).toBeVisible();
  await seek(page, 4);
  await page.keyboard.press('j');
  await expect(player.getByText('Reverse 1x', { exact: true })).toBeVisible();
  await expect.poll(() => cutTime(page), { timeout: 60_000 }).toBeLessThan(3.5);
  await page.keyboard.press('k');

  await seek(page, 0);
  await page.keyboard.press('l');
  await expect(player.getByRole('button', { name: 'Pause' })).toBeVisible();
  await page.keyboard.press('l');
  await expect(player.getByText('2x', { exact: true })).toBeVisible();
  await page.keyboard.press('k');
  await expect(player.getByRole('button', { name: 'Play' })).toBeVisible();
});

test('the step buttons and arrow keys move one frame', async ({ page, cut }) => {
  const player = panel(page, 'Player');
  await expect(clipBlock(page, await cut.clip('V1'))).toBeVisible();
  const at = (time: string) => player.getByText(time, { exact: true });
  await player.getByRole('button', { name: 'Go to start' }).click();
  await expect(at('00:00:00:00')).toBeVisible();
  await player.getByRole('button', { name: 'Forward one frame' }).click();
  await expect(at('00:00:00:01')).toBeVisible();
  await player.getByRole('button', { name: 'Back one frame' }).click();
  await expect(at('00:00:00:00')).toBeVisible();
  await releaseFocus(page);
  await page.keyboard.press('Shift+ArrowRight');
  await expect(at('00:00:01:00')).toBeVisible();
  await page.keyboard.press('ArrowLeft');
  await expect(at('00:00:00:29')).toBeVisible();
});
