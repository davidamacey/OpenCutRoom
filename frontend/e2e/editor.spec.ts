/**
 * The editor against a running stack, with Scarlet's sample project:
 * `BASE_URL=http://localhost:5673 E2E_CHANNEL=chrome E2E_PASSWORD=... npm run test:e2e`.
 * The preview is H.264, which Playwright's own Chromium can't decode, so use an installed Chrome.
 */
import { expect, test, type Page } from '@playwright/test';

async function openSample(page: Page): Promise<string> {
  const password = process.env.E2E_PASSWORD;
  if (password) {
    await page.goto('/login');
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.waitForURL((url) => url.pathname === '/');
  } else {
    await page.goto('/');
  }
  await page.getByRole('button', { name: 'Sample project' }).first().click();
  await page.waitForURL(/\/p\//);
  return new URL(page.url()).pathname;
}

async function deleteProject(page: Page, path: string): Promise<void> {
  await page.goto('/');
  const card = page.getByRole('article').filter({ has: page.locator(`a[href="${path}"]`) });
  await card.getByRole('button', { name: /^Delete / }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Delete' }).click();
  await expect(card).toHaveCount(0);
}

const cutTime = (page: Page) =>
  page.getByLabel('The cut').evaluate((video) => (video as HTMLVideoElement).currentTime);

test('plays the sample cut and steps through it', async ({ page }) => {
  const path = await openSample(page);
  const player = page.getByRole('region', { name: 'Player' });
  await expect(player.getByRole('button', { name: 'Play' })).toBeEnabled();

  await player.getByRole('button', { name: 'Play' }).click();
  await expect.poll(() => cutTime(page), { timeout: 60_000 }).toBeGreaterThan(1);
  await page.keyboard.press('k');
  await expect(player.getByRole('button', { name: 'Play' })).toBeVisible();

  await page.keyboard.press('Home');
  await expect(player.getByText('0:00.00', { exact: true })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(player.getByText('0:00.01', { exact: true })).toBeVisible();

  await expect(page.getByRole('tab', { name: /Needs review/ })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Media' }).getByRole('listitem')).not.toHaveCount(
    0
  );
  await deleteProject(page, path);
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 430, height: 930 } });

  test('stacks the panels without scrolling sideways', async ({ page }) => {
    const path = await openSample(page);
    for (const name of ['Player', 'Review', 'Media', 'Timeline', 'Assistant']) {
      await expect(page.getByRole('region', { name })).toBeAttached();
    }
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth
    );
    expect(overflow).toBeLessThanOrEqual(0);
    await deleteProject(page, path);
  });
});
