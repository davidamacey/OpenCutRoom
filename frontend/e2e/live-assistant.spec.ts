/** With a real model (E2E_ASSISTANT=1): a request makes a change that is reviewed, kept or taken back. */
import { openReview } from './support/editor';
import { expect, test } from './support/test';

const ANSWER_MS = 5 * 60_000;

test('a request makes a change to review, which Keep saves and Reject takes back', async ({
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

  const ask = async (request: string) => {
    await page.getByRole('tab', { name: 'Assistant', exact: true }).click();
    await assistant.getByRole('combobox', { name: /^(Describe an edit|Reply)/ }).fill(request);
    await assistant.getByRole('button', { name: 'Send' }).click();
    await openReview(page);
    await review.getByRole('tab', { name: /Needs review/ }).click();
    await expect(review.getByRole('button', { name: 'Keep' })).toBeVisible({ timeout: ANSWER_MS });
  };
  const clips = async () => (await cut.clips('V1')).length;

  await ask('Split the clip on track V1 at exactly 4 seconds. Change nothing else.');
  await review.getByRole('button', { name: 'Keep' }).click();
  await expect(review.getByRole('button', { name: 'Keep' })).toHaveCount(0);
  await expect.poll(clips).toBe(2);

  await ask('Delete the second clip on track V1. Change nothing else.');
  await review.getByRole('button', { name: 'Reject' }).click();
  await expect(review.getByRole('button', { name: 'Keep' })).toHaveCount(0);
  await expect.poll(clips).toBe(2);
});
