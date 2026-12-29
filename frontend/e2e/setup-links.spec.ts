/**
 * What needs a connection says so and links to Settings. A run with a model (E2E_ASSISTANT=1) or Hearth
 * (E2E_HEARTH=1) checks the set-up panel in place of that message.
 */
import { openEditor } from './support/editor';
import { stack } from './support/env';
import { expect, test } from './support/test';

test('the transcript panel sends you to Settings while there is no transcriber', async ({
  page,
  cut,
}) => {
  await expect(page).toHaveURL(cut.path);
  await page.getByRole('tab', { name: 'Transcript', exact: true }).click();
  const transcript = page.getByRole('region', { name: 'Transcript' });
  if (stack.transcript) {
    await expect(transcript.getByText('No transcriber is set up.')).toHaveCount(0);
    return;
  }
  await expect(transcript.getByText('No transcriber is set up.')).toBeVisible();
  await expect(transcript.getByRole('button', { name: 'Transcribe', exact: true })).toBeDisabled();
  await transcript.getByRole('link', { name: 'Add OpenTranscribe in Settings' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
});

test('the assistant and Quick edits offer a model, or Settings to set one up', async ({
  page,
  project,
}) => {
  await openEditor(page, project);
  const assistant = page.getByRole('region', { name: 'Assistant' });
  if (stack.assistant) {
    await expect(assistant.getByRole('combobox', { name: 'Model' })).toBeVisible();
    return;
  }
  const link = { name: 'Set one up in Settings' };
  await expect(assistant.getByRole('link', link)).toHaveAttribute('href', '/settings');
  await expect(assistant.getByRole('button', { name: 'Send' })).toBeDisabled();
  await page.getByRole('tab', { name: 'Quick edits', exact: true }).click();
  await page.getByRole('region', { name: 'Quick edits' }).getByRole('link', link).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
});

test('Generate offers a model, or Settings to set one up', async ({ page, project }) => {
  await page.goto(`${project.path}/generate`);
  if (stack.hearth) {
    await expect(page.getByRole('radiogroup', { name: 'What to make' })).toBeVisible();
    return;
  }
  await expect(page.getByText('Generation is not set up', { exact: true })).toBeVisible();
  await page.getByRole('link', { name: 'Open Settings' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
});

test(
  'the project library sends you to Settings while OpenProcessor is not set up',
  { tag: '@alone' },
  async ({ page, monitor }) => {
    // cutroom's answer for the libraries while there is no address: 409 op_not_configured, which the dialog shows.
    monitor.allow(
      /^http 409 GET \/api\/op\/projects$/,
      'OpenProcessor is not set up on this stack'
    );
    await page.goto('/');
    await page.getByRole('button', { name: 'From album' }).click();
    const dialog = page.getByRole('dialog', { name: 'New project from the library' });
    await expect(dialog.getByText('OpenProcessor is not set up', { exact: true })).toBeVisible();
    await dialog.getByRole('link', { name: 'Open Settings' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
  }
);
