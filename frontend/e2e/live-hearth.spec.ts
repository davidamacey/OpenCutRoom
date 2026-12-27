/** With Hearth (E2E_HEARTH=1): its models make a picture and a sound, and its sound service finds a free one. */
import { expect, test } from './support/test';

const GENERATE_MS = 10 * 60_000;

test('generates a picture into the project', async ({ page, project }) => {
  test.setTimeout(GENERATE_MS + 60_000);
  await page.goto(`${project.path}/generate`);
  const form = page.getByRole('region', { name: 'Generate', exact: true });
  await form.getByRole('radio', { name: 'Picture' }).click();
  await expect(form.getByLabel('Model', { exact: true }).locator('option')).not.toHaveCount(0);
  await form.getByLabel('Prompt', { exact: true }).fill('A red bicycle against a white wall');
  await form.getByRole('button', { name: 'Generate' }).click();

  const queue = page.getByRole('region', { name: 'Queue' });
  await expect(queue.getByText('Done', { exact: true })).toBeVisible({ timeout: GENERATE_MS });
  await project.waitForMedia(1);
  await expect(
    page.getByRole('region', { name: 'Generated files' }).getByRole('listitem')
  ).toHaveCount(1);
});

test('makes a short sound effect on the local model, and it can be heard', async ({
  page,
  project,
}) => {
  test.setTimeout(GENERATE_MS + 60_000);
  await page.goto(`${project.path}/generate`);
  await page.getByRole('radio', { name: 'Sound', exact: true }).click();
  await page.getByRole('radio', { name: 'Sound effect', exact: true }).click();
  await page.getByLabel('Prompt').fill('rain falling on a tent');
  await page.getByLabel('Length (seconds)').fill('4');
  await page.getByRole('button', { name: 'Generate', exact: true }).click();

  const player = page.getByRole('region', { name: 'Queue' }).locator('audio');
  await expect(player).toBeVisible({ timeout: GENERATE_MS });
  await player.evaluate((a: HTMLAudioElement) => a.load());
  await expect.poll(() => player.evaluate((a: HTMLAudioElement) => a.duration)).toBeGreaterThan(1);
  await project.waitForMedia(1);
});

test('finds a free sound, and adds it with its licence', async ({ page, project }) => {
  test.setTimeout(5 * 60_000);
  await page.goto(project.path);
  await page.getByRole('button', { name: 'Sounds', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Free music and sounds' });
  await dialog.getByRole('radio', { name: /effect/i }).click();
  await dialog.getByLabel('Search words').fill('rain');
  await dialog.getByRole('button', { name: 'Search', exact: true }).click();

  await dialog.getByRole('button', { name: 'Add to media' }).first().click({ timeout: 60_000 });
  await expect(dialog.getByText(/is in the project’s media/)).toBeVisible({ timeout: 3 * 60_000 });
  await project.waitForMedia(1);
});
