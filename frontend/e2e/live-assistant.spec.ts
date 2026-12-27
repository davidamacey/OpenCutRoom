/** With a real model (E2E_ASSISTANT=1): a change that was asked for is made at once, and is kept or taken back. */
import { openReview } from './support/editor';
import { expect, test } from './support/test';

const ANSWER_MS = 5 * 60_000;

test('a requested change is made and listed under Done, where Keep keeps it and Reject takes it back', async ({
  page,
  cut,
}) => {
  test.setTimeout(2 * ANSWER_MS + 60_000);
  const assistant = page.getByRole('region', { name: 'Assistant' });
  const review = page.getByRole('region', { name: 'Review' });
  const model = assistant.getByRole('combobox', { name: 'Model' });
  await expect(model).toBeVisible();
  // The cheapest model on offer does for this.
  const cheap = model.locator('option').filter({ hasText: /haiku/i }).first();
  if (await cheap.count()) await model.selectOption((await cheap.getAttribute('value')) ?? '');
  /** Where in its file the cut now starts. */
  const startsAt = async () => Math.round((await cut.clips('V1'))[0].sourceIn);

  const ask = async (request: string, expected: number) => {
    await page.getByRole('tab', { name: 'Assistant', exact: true }).click();
    await assistant.getByRole('combobox', { name: /^(Describe an edit|Reply)/ }).fill(request);
    await assistant.getByRole('button', { name: 'Send' }).click();
    await expect.poll(startsAt, { timeout: ANSWER_MS }).toBe(expected);
    await openReview(page);
    await review.getByRole('tab', { name: /Done/ }).click();
  };

  // A model may record one edit as more than one change, so every card is dealt with.
  const keep = review.getByRole('button', { name: 'Keep', exact: true });
  const waiting = review.getByRole('article').filter({ has: keep });

  await ask('Delete the first 3 seconds of the video. Change nothing else.', 3);
  await expect(keep.first()).toBeVisible();
  for (let left = await keep.count(); left > 0; left -= 1) {
    await keep.first().click();
    await expect(keep).toHaveCount(left - 1);
  }
  await expect.poll(startsAt).toBe(3);

  await ask('Delete the first 2 seconds of the video as it is now. Change nothing else.', 5);
  await expect(waiting.first()).toBeVisible();
  for (let left = await waiting.count(); left > 0; left -= 1) {
    await waiting.first().getByRole('button', { name: 'Reject', exact: true }).click();
    await expect(waiting).toHaveCount(left - 1);
  }
  await expect.poll(startsAt).toBe(3);
});
