/** Titles from the templates against the real engine, and the safe zones over the player. */
import type { Locator, Page } from '@playwright/test';
import { clipBlock, panel, saved, seek } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** Chrome draws the graphic frame by frame. */
const RENDER_MS = 120_000;

async function addDialog(page: Page): Promise<Locator> {
  await page.getByRole('button', { name: 'Add title', exact: true }).click();
  return page.getByRole('dialog', { name: 'Add title', exact: true });
}

const field = (dialog: Locator, name: string): Locator =>
  dialog.getByRole('textbox', { name, exact: true });

const titleClip = async (project: Project) => (await project.clips('V2'))[0];

test('previews a title, adds it over the cut and changes its words', async ({ page, cut }) => {
  test.slow();
  await seek(page, 2);
  const dialog = await addDialog(page);
  await dialog.getByRole('combobox', { name: 'Template', exact: true }).selectOption('lower-third');
  await field(dialog, 'Name').fill('<script>Ada</script>');
  await field(dialog, 'Role').fill('Engineer');

  await dialog.getByRole('button', { name: 'Preview', exact: true }).click();
  await expect(dialog.getByRole('img', { name: 'Title preview', exact: true })).toBeVisible({
    timeout: RENDER_MS,
  });
  // A preview adds nothing to the project.
  expect((await cut.media()).filter((m) => m.kind === 'graphic')).toHaveLength(0);

  await dialog.getByRole('button', { name: 'Add to timeline', exact: true }).click();
  await expect(dialog).toBeHidden({ timeout: RENDER_MS });
  await saved(page);
  await expect.poll(async () => (await cut.clips('V2')).length).toBe(1);
  const placed = await titleClip(cut);
  expect(placed.timelineIn).toBeCloseTo(2, 1);
  expect(placed.sourceOut - placed.sourceIn).toBeCloseTo(5, 1);

  await clipBlock(page, placed).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Picture', exact: true }).click();
  await inspector.getByRole('button', { name: 'Edit title', exact: true }).click();
  const edit = page.getByRole('dialog', { name: 'Edit title', exact: true });
  // The script typed as a name came back as the words it is.
  await expect(field(edit, 'Name')).toHaveValue('<script>Ada</script>', { timeout: RENDER_MS });
  await expect(field(edit, 'Role')).toHaveValue('Engineer');
  await field(edit, 'Name').fill('Grace');
  await edit.getByRole('button', { name: 'Update title', exact: true }).click();
  await expect(edit).toBeHidden({ timeout: RENDER_MS });
  await saved(page);
  await expect.poll(async () => (await titleClip(cut)).mediaId).not.toBe(placed.mediaId);
  expect((await titleClip(cut)).id).toBe(placed.id);
});

test('names a font that is not installed and offers the installed ones', async ({ page, cut }) => {
  test.slow();
  const dialog = await addDialog(page);
  await field(dialog, 'Title').fill('Hello');
  await dialog.getByRole('combobox', { name: 'Font', exact: true }).selectOption('other');
  await field(dialog, 'Font name').fill('No Such Face');
  await dialog.getByRole('button', { name: 'Add to timeline', exact: true }).click();
  const warning = dialog.getByRole('alert');
  await expect(warning).toContainText('"No Such Face"', { timeout: RENDER_MS });
  // The image ships the Liberation fonts.
  await warning.getByRole('button', { name: 'Use Liberation Sans', exact: true }).click();
  await dialog.getByRole('button', { name: 'Add to timeline', exact: true }).click();
  await expect(dialog).toBeHidden({ timeout: RENDER_MS });
  await saved(page);
  await expect.poll(async () => (await cut.clips('V2')).length).toBe(1);
});

test('shows a phone format’s safe area and a caption that leaves it', async ({ page, cut }) => {
  await panel(page, 'Timeline')
    .getByLabel('Import SRT')
    .setInputFiles({
      name: 'low.srt',
      mimeType: 'application/x-subrip',
      buffer: Buffer.from('1\n00:00:00,000 --> 00:00:04,000\nA caption near the bottom\n'),
    });
  await saved(page);
  await expect
    .poll(async () => (await cut.timeline()).tracks.some((t) => t.kind === 'caption'))
    .toBe(true);

  const player = panel(page, 'Player');
  const zones = player.getByRole('combobox', { name: 'Safe zones', exact: true });
  await zones.selectOption('9:16');
  await expect(player.getByRole('img', { name: '9:16 safe area', exact: true })).toBeVisible();
  await expect(
    player.getByText('1 caption leaves the 9:16 safe area', { exact: true })
  ).toBeVisible();
  await zones.selectOption('');
  await expect(player.getByRole('img', { name: '9:16 safe area', exact: true })).toBeHidden();
});
