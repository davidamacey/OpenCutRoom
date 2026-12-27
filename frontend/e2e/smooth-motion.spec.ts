/** Smooth slow motion: a slowed clip is swapped for a copy with the pictures in between, once the change is kept. */
import { clipDuration } from '@scarlet/timeline';
import { clipBlock, openReview, panel, saved } from './support/editor';
import { expect, test } from './support/test';

/** ffmpeg draws the pictures on the processor. */
const DRAWING_MS = 4 * 60_000;

test('a slowed clip is given the pictures it lacks', async ({ page, cut }) => {
  test.setTimeout(DRAWING_MS + 2 * 60_000);
  const original = await cut.clip('V1');
  await clipBlock(page, original).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Picture', exact: true }).click();
  await inspector.getByText('Speed', { exact: true }).click();
  const smooth = inspector.getByRole('button', { name: 'Make the slow motion smooth' });
  await expect(smooth).toBeHidden();

  const speed = inspector.getByRole('spinbutton', { name: 'Speed (times)', exact: true });
  await speed.fill('0.5');
  await speed.press('Enter');
  await expect.poll(async () => (await cut.clip('V1')).speed).toBe(0.5);
  await saved(page);
  const slowed = await cut.clip('V1');

  await smooth.click();
  await expect(inspector.getByText('The smooth copy waits in Review.')).toBeVisible({
    timeout: DRAWING_MS,
  });
  expect((await cut.clip('V1')).mediaId).toBe(original.mediaId);

  await openReview(page);
  await panel(page, 'Review').getByRole('button', { name: 'Keep', exact: true }).first().click();
  await expect.poll(async () => (await cut.clip('V1')).mediaId).not.toBe(original.mediaId);

  const kept = await cut.clip('V1');
  expect(kept.speed).toBe(0.5);
  expect(clipDuration(kept)).toBeCloseTo(clipDuration(slowed), 1);
  // Twice the file's 30 pictures a second, so that half speed has one for every frame.
  const copy = (await cut.media()).find((m) => m.id === kept.mediaId);
  expect(copy?.name).toBe('bars (smooth).mov');
  expect(copy?.fps).toBeCloseTo(60, 0);
  await expect(panel(page, 'Media').getByText('bars (smooth).mov')).toBeVisible();
});
