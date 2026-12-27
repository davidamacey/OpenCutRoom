/** Settings > About names the AI models with their licences and credits, also on a phone. */
import { expect, test } from './support/test';

for (const [screen, size] of [
  ['a desktop', { width: 1440, height: 900 }],
  ['a phone', { width: 390, height: 844 }],
] as const) {
  test(`the AI model licences are listed on ${screen}`, async ({ page }, info) => {
    await page.setViewportSize(size);
    await page.goto('/settings');
    const list = page.getByRole('region', { name: 'Model licences' });
    await expect(list.getByRole('link').first()).toBeVisible();
    await expect(list).toContainText('LTX');
    await expect(list).toContainText('Built with Fish Audio');
    await expect(list).toContainText('NVIDIA Corporation, CC BY 4.0');
    await list.scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath('ai-models.png') });
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      size.width
    );
  });
}
