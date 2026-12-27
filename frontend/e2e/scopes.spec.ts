/** The scopes under the player, drawn by cutroom's FFmpeg from the real engine's frame. */
import { seek } from './support/editor';
import { expect, test } from './support/test';

test('draws the four scopes of the frame under the playhead', async ({
  page,
  cut: _cut,
  monitor,
}) => {
  // Closing the panel or leaving the page can cancel a picture still loading.
  monitor.allow(
    /^requestfailed image GET \/api\/projects\/[^/]+\/scopes\?\S+ net::ERR_ABORTED$/,
    'a scope nobody waits for any more is cancelled'
  );
  await seek(page, 2);
  const scopes = page.getByRole('region', { name: 'Scopes', exact: true });
  await scopes.getByRole('button', { name: 'Scopes', exact: true }).click();

  const kinds = [
    ['Waveform', 'waveform'],
    ['Parade', 'parade'],
    ['Vectorscope', 'vectorscope'],
    ['Histogram', 'histogram'],
  ] as const;
  for (const [label, kind] of kinds) {
    await scopes.getByRole('radio', { name: label, exact: true }).click();
    const picture = scopes.getByRole('img', {
      name: `The ${kind} of the frame at 00:00:02:00`,
      exact: true,
    });
    // Loaded, so the image's FFmpeg has the filter.
    await expect
      .poll(() => picture.evaluate((img: HTMLImageElement) => img.naturalWidth), {
        timeout: 30_000,
      })
      .toBeGreaterThan(0);
  }
  await expect(scopes.getByRole('alert')).toHaveCount(0);
});
