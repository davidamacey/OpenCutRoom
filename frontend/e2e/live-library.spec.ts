/**
 * With OpenProcessor (E2E_LIBRARY=1), whose library has at least one memory: the library is found, searched, and a
 * memory's photos are copied into a project. Nothing is written to the library.
 */
import type { Page } from '@playwright/test';
import { panel } from './support/editor';
import { expect, test } from './support/test';

const PULL_MS = 3 * 60_000;

interface Memory {
  memory_id: string;
  title: string;
  photo_count: number;
}

async function items<T>(page: Page, path: string): Promise<T[]> {
  const response = await page.request.get(path);
  expect(response.status(), path).toBe(200);
  return ((await response.json()) as { items: T[] }).items;
}

test('the library is listed and a moment search finds something', async ({ page }) => {
  const libraries = await items<{ id: string }>(page, '/api/op/projects');
  expect(libraries.length).toBeGreaterThan(0);
  expect(await items(page, '/api/op/moments?q=people&limit=5')).not.toHaveLength(0);
});

test('a memory from the library lands in the project, every photo of it', async ({
  page,
  project,
}) => {
  test.setTimeout(PULL_MS + 60_000);
  const [library] = await items<{ id: string }>(page, '/api/op/projects');
  const memories = await items<Memory>(page, `/api/op/projects/${library.id}/memories`);
  const smallest = memories
    .filter((m) => m.photo_count > 0)
    .sort((a, b) => a.photo_count - b.photo_count)[0];
  expect(smallest, 'the library needs a memory with photos in it').toBeDefined();

  await page.goto(project.path);
  await panel(page, 'Media').getByRole('button', { name: 'Library', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Add from the library' });
  await dialog.getByRole('tab', { name: 'Memories' }).click();
  await dialog.getByText(smallest.title, { exact: true }).first().click();
  await dialog.getByRole('button', { name: 'Add to project' }).click();

  await project.waitForMedia(smallest.photo_count, PULL_MS);
});
