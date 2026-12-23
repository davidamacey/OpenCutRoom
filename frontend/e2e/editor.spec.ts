/**
 * The editor against a running stack, with Scarlet's sample project:
 * `BASE_URL=http://localhost:5673 E2E_CHANNEL=chrome E2E_PASSWORD=... npm run test:e2e`.
 * The preview is H.264, which Playwright's own Chromium can't decode, so use an installed Chrome.
 */
import { expect, test, type Page } from '@playwright/test';

async function signIn(page: Page): Promise<void> {
  const password = process.env.E2E_PASSWORD;
  if (password) {
    await page.goto('/login');
    await page.getByLabel('Password').fill(password);
    await page.getByRole('button', { name: 'Sign in' }).click();
    await page.waitForURL((url) => url.pathname === '/');
  } else {
    await page.goto('/');
  }
}

async function openSample(page: Page): Promise<string> {
  await signIn(page);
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
  await expect(player.getByText('0:00:00', { exact: true })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(player.getByText('0:00:01', { exact: true })).toBeVisible();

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

test.describe('on a desktop', () => {
  const height = async (page: Page, locator: ReturnType<Page['getByRole']>) =>
    (await locator.boundingBox())?.height ?? 0;

  test('fills the window: the picture and the timeline get real room, and the page does not scroll', async ({
    page,
  }) => {
    const path = await openSample(page);
    const video = page.getByLabel('The cut');
    const timeline = page.getByRole('region', { name: 'Timeline' });
    await expect(timeline).toBeVisible();
    expect(await height(page, video)).toBeGreaterThan(200);
    expect(await height(page, timeline)).toBeGreaterThan(300);
    const scroll = await page.evaluate(
      () => document.documentElement.scrollHeight - document.documentElement.clientHeight
    );
    expect(scroll).toBeLessThanOrEqual(0);

    for (const size of [
      { width: 1280, height: 800 },
      { width: 1920, height: 1080 },
    ]) {
      await page.setViewportSize(size);
      await expect.poll(() => height(page, video)).toBeGreaterThan(150);
    }

    // The bar between the panels gives the timeline more room from the keyboard.
    await page.setViewportSize({ width: 1440, height: 900 });
    const split = page.getByRole('separator', { name: 'Resize the timeline' });
    const was = await height(page, timeline);
    await split.focus();
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => height(page, timeline)).toBeGreaterThan(was);
    await deleteProject(page, path);
  });

  test('a new project gets a timeline with tracks to place the first clip on', async ({ page }) => {
    await signIn(page);
    await page.getByRole('button', { name: 'New project' }).first().click();
    await page.getByRole('dialog').getByRole('textbox').fill('First timeline e2e');
    await page.getByRole('dialog').getByRole('button', { name: 'Create' }).click();
    await page.waitForURL(/\/p\//);
    const timeline = page.getByRole('region', { name: 'Timeline' });
    await expect(timeline.getByText('V1', { exact: true })).toBeVisible();
    await expect(timeline.getByText('A1', { exact: true })).toBeVisible();
    await deleteProject(page, new URL(page.url()).pathname);
  });
});
