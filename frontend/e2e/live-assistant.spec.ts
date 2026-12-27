/** With a real model (E2E_ASSISTANT=1): a change that was asked for is made at once, and is kept or taken back. */
import type { Locator, Page } from '@playwright/test';
import { openReview } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

const ANSWER_MS = 5 * 60_000;

/** Ask for the first three seconds to go, and wait for the change to be made and listed under Done. */
async function askForACut(page: Page, cut: Project): Promise<Locator> {
  const assistant = page.getByRole('region', { name: 'Assistant' });
  const review = page.getByRole('region', { name: 'Review' });
  const model = assistant.getByRole('combobox', { name: 'Model' });
  await expect(model).toBeVisible();
  // The cheapest model on offer does for this.
  const cheap = model.locator('option').filter({ hasText: /haiku/i }).first();
  if (await cheap.count()) await model.selectOption((await cheap.getAttribute('value')) ?? '');

  await page.getByRole('tab', { name: 'Assistant', exact: true }).click();
  await assistant
    .getByRole('combobox', { name: /^(Describe an edit|Reply)/ })
    .fill('Delete the first 3 seconds of the video. Change nothing else.');
  await assistant.getByRole('button', { name: 'Send' }).click();
  await expect.poll(() => startsAt(cut), { timeout: ANSWER_MS }).toBe(3);
  await openReview(page);
  await review.getByRole('tab', { name: /Done/ }).click();
  await expect(review.getByRole('article').first()).toBeVisible();
  return review;
}

/** Where in its file the cut now starts. */
const startsAt = async (cut: Project) => Math.round((await cut.clips('V1'))[0].sourceIn);

/** A model may record one edit as more than one change, so every card that offers `name` is dealt with. */
async function pressOnEveryCard(review: Locator, name: string) {
  const buttons = review.getByRole('button', { name, exact: true });
  await expect(buttons.first()).toBeVisible();
  // One click may settle changes that go together, so only require that each one settles something.
  for (let left = await buttons.count(); left > 0; left = await buttons.count()) {
    await buttons.first().click();
    await expect.poll(() => buttons.count()).toBeLessThan(left);
  }
}

test('a requested change is made at once, and Keep marks it kept', async ({ page, cut }) => {
  test.setTimeout(ANSWER_MS + 60_000);
  const review = await askForACut(page, cut);
  await pressOnEveryCard(review, 'Keep');
  await expect(review.getByRole('button', { name: 'Undo keep' }).first()).toBeVisible();
  expect(await startsAt(cut)).toBe(3);
});

test('a requested change is made at once, and Reject takes it back', async ({ page, cut }) => {
  test.setTimeout(ANSWER_MS + 60_000);
  const review = await askForACut(page, cut);
  await pressOnEveryCard(review, 'Reject');
  await expect.poll(() => startsAt(cut)).toBe(0);
});
