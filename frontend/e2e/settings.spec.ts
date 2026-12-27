/** Every section of Settings shows, Test takes what is typed, and the two things that save without a service. */
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './support/test';

const card = (page: Page, name: string): Locator =>
  page
    .locator('form.surface, div.surface')
    .filter({ has: page.getByRole('heading', { level: 3, name, exact: true }) })
    .last();

test('every section and card renders', async ({ page }) => {
  await page.goto('/settings');
  for (const name of ['AI models', 'Suite connections', 'Exports', 'Open WebUI tools']) {
    await expect(page.getByRole('heading', { level: 2, name, exact: true })).toBeVisible();
  }
  for (const name of [
    'Default model',
    'Claude',
    'Local model',
    'Ollama',
    'OpenRouter',
    'Custom endpoint',
    'Agent programs',
    'OpenProcessor',
    'Hearth',
    'OpenTranscribe',
    'OpenSpeakers',
  ]) {
    await expect(card(page, name)).toBeVisible();
  }
});

test('Test is offered once something is typed, without saving it', async ({ page }) => {
  await page.goto('/settings');
  for (const [name, field] of [
    ['Local model', 'Address'],
    ['Custom endpoint', 'Address'],
    ['OpenRouter', 'Key'],
    ['OpenProcessor', 'Address'],
    ['Hearth', 'Address'],
    ['OpenTranscribe', 'Address'],
    ['OpenSpeakers', 'Address'],
  ]) {
    const form = card(page, name);
    const button = form.getByRole('button', { name: 'Test', exact: true });
    await form.getByLabel(field, { exact: true }).fill('');
    if (field === 'Address') await expect(button).toBeDisabled();
    await form
      .getByLabel(field, { exact: true })
      .fill(field === 'Key' ? 'not-a-real-key' : 'http://unreachable.invalid');
    await expect(button, name).toBeEnabled();
  }
  const library = card(page, 'OpenProcessor');
  await library.getByRole('button', { name: 'Test', exact: true }).click();
  await expect(library.getByRole('status')).toContainText('Nothing answers at that address.');
  await page.reload();
  await expect(card(page, 'OpenProcessor').getByLabel('Address')).toHaveValue('');
});

test('a films folder must be a full path', async ({ page }) => {
  await page.goto('/settings');
  const films = page.getByLabel('Films folder');
  await films.fill('films');
  await expect(page.getByRole('alert').filter({ hasText: 'full path' })).toBeVisible();
  await expect(
    page.locator('form').filter({ has: films }).getByRole('button', { name: 'Save' })
  ).toBeDisabled();
});

test('makes a key for Open WebUI and revokes it', async ({ page }) => {
  await page.goto('/settings');
  const tools = page.getByRole('region', { name: 'Open WebUI tools' });
  await tools.getByLabel('Name', { exact: true }).fill('e2e key');
  await tools.getByRole('button', { name: 'Make a key' }).click();
  await tools.getByRole('button', { name: 'Done' }).click();
  await expect(tools.getByRole('listitem').filter({ hasText: 'e2e key' })).toBeVisible();
  await tools.getByRole('button', { name: 'Revoke' }).click();
  await page
    .getByRole('dialog', { name: 'Revoke key' })
    .getByRole('button', { name: 'Revoke' })
    .click();
  await expect(tools.getByText('No keys yet.')).toBeVisible();
});
