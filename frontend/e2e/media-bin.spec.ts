/** The media bin: folders, set aside and restore, ratings and keywords, search, and adding from the library. */
import { openEditor } from './support/editor';
import { expect, test } from './support/test';

test('a file moved to a folder is found there, and set aside and restored', async ({
  page,
  project,
}) => {
  await project.upload('bars.mp4');
  await openEditor(page, project);
  const bin = page.getByRole('region', { name: 'Media', exact: true });
  const row = bin.getByRole('button', { name: /^bars\.mp4/ });
  const details = page.getByRole('dialog', { name: 'bars.mp4' });
  const folder = bin.getByRole('combobox', { name: 'Folder', exact: true });

  await bin.getByRole('button', { name: 'New folder' }).click();
  await bin.getByRole('textbox', { name: 'Folder name' }).fill('Interviews');
  await bin.getByRole('button', { name: 'Create' }).click();
  // The new folder is shown once it exists; choosing another before then would be overridden.
  await expect(folder).toHaveValue('Interviews');
  await folder.selectOption('');
  await bin.getByRole('button', { name: 'Details of bars.mp4' }).click();
  await details.getByRole('combobox', { name: 'In folder' }).selectOption('Interviews');
  await details.getByRole('button', { name: 'Close' }).click();
  await folder.selectOption('Interviews');
  await expect(row).toBeVisible();

  await bin.getByRole('button', { name: 'Details of bars.mp4' }).click();
  await details.getByRole('button', { name: 'Set aside' }).click();
  await expect(row).toHaveCount(0);
  await bin.getByText('1 file set aside').click();
  await bin.getByRole('button', { name: 'Restore' }).click();
  await folder.selectOption('');
  await expect(row).toBeVisible();
});

test('a rating and a keyword survive a reload and filter the bin', async ({ page, project }) => {
  await project.upload('bars.mp4');
  await project.upload('card.png');
  await openEditor(page, project);
  const bin = page.getByRole('region', { name: 'Media', exact: true });
  const details = page.getByRole('dialog', { name: 'bars.mp4' });

  await bin.getByRole('button', { name: 'Details of bars.mp4' }).click();
  await details.getByRole('combobox', { name: 'Rating' }).selectOption('4');
  await details.getByRole('textbox', { name: /^Keywords/ }).fill('interview, best');
  await details.getByRole('button', { name: 'Save' }).click();
  await details.getByRole('button', { name: 'Close' }).click();
  await page.reload();

  await bin.getByRole('combobox', { name: 'Keyword' }).selectOption('interview');
  await expect(bin.getByRole('button', { name: /^bars\.mp4/ })).toBeVisible();
  await expect(bin.getByRole('button', { name: /^card\.png/ })).toHaveCount(0);
  await bin.getByRole('combobox', { name: 'Keyword' }).selectOption('');
  await bin.getByRole('combobox', { name: 'Rating', exact: true }).selectOption('5');
  await expect(bin.getByRole('button', { name: /^bars\.mp4/ })).toHaveCount(0);
});

// Needs a library: run against a stack with OpenProcessor set up.
test.fixme('items picked in the library are added to the open project', async () => {});
