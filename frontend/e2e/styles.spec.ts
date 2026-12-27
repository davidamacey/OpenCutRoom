/** The styles page, as far as it works without a model: a project's style, and a study's videos. */
import { expect, test } from './support/test';
import { fixture } from './support/env';

const STYLES = '/engine/api/style-guides';

test('a saved style is picked for a project and taken off again', async ({ page, project }) => {
  const name = `${project.name.toLowerCase().replace(' ', '-')}-look`;
  const made = await page.request.post(STYLES, {
    data: { name, description: 'Short cuts and large captions' },
  });
  await expect(made).toBeOK();
  const { styleGuide } = (await made.json()) as { styleGuide: { id: string } };

  try {
    await page.goto('/styles');
    await expect(page.getByRole('region', { name: 'Saved styles' })).toContainText(`@${name}`);
    const section = page.getByRole('region', { name: "A project's style" });
    const choose = () =>
      section.getByRole('combobox', { name: /^Project/ }).selectOption(project.id);
    const style = section.getByRole('combobox', { name: /^Style/ });
    const notices = page.getByRole('region', { name: 'Notifications' });

    await choose();
    await style.selectOption(styleGuide.id);
    await expect(notices).toContainText(`The project now uses @${name}.`);
    await page.reload();
    await choose();
    await expect(style).toHaveValue(styleGuide.id);

    await style.selectOption('');
    await expect(notices).toContainText('The project has no style of its own now.');
    await page.reload();
    await choose();
    await expect(style).toHaveValue('');
  } finally {
    await page.request.delete(`${STYLES}/${styleGuide.id}`);
  }
});

test('a study takes a video, gives it back and is deleted', async ({ page }) => {
  await page.goto('/styles');
  const studies = page.getByRole('region', { name: 'Studies' });
  const remove = studies.getByRole('button', { name: /^Delete / });
  await expect(studies.getByRole('button', { name: 'New study' })).toBeEnabled();
  await expect(studies.getByText('No studies yet.')).toBeVisible();

  await studies.getByRole('button', { name: 'New study' }).click();
  const state = studies.getByRole('status');
  await expect(state).toContainText('No videos yet');

  await studies.getByRole('textbox', { name: 'Video link' }).fill('not a link');
  await studies.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(studies.getByRole('alert')).toContainText('starts with https://');

  await studies.getByLabel('Add videos').setInputFiles(fixture('bars.mp4'));
  const videos = studies.getByRole('list', { name: 'Reference videos' });
  await expect(videos).toContainText('bars.mp4');
  await expect(state).toContainText('Ready to study', { timeout: 90_000 });

  await videos.getByRole('button', { name: 'Remove bars.mp4' }).click();
  await expect(state).toContainText('No videos yet');
  await expect(videos).toBeHidden();

  await remove.click();
  const dialog = page.getByRole('dialog', { name: 'Delete study' });
  await dialog.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(studies.getByText('No studies yet.')).toBeVisible();
});
