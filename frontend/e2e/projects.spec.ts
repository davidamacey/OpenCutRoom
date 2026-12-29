/** Projects: a new one, taking files in, Scarlet's sample, and delete. */
import { lane, openReview, panel } from './support/editor';
import { fixture } from './support/env';
import { Project, projectName } from './support/project';
import { expect, test } from './support/test';

test(
  'a new project gets a timeline, takes files from this computer and the server, and is deleted',
  { tag: '@alone' },
  async ({ page }) => {
    const name = projectName();
    await page.goto('/');
    await page.getByRole('button', { name: 'New project' }).first().click();
    const naming = page.getByRole('dialog', { name: 'New project' });
    await naming.getByLabel('Name').fill(name);
    await naming.getByRole('button', { name: 'Create' }).click();
    await page.waitForURL(/\/p\//);
    const project = Project.current(page, name);
    await expect(lane(page, 'V1')).toBeVisible();
    await expect(lane(page, 'A1')).toBeVisible();

    const media = panel(page, 'Media');
    const add = page.getByRole('dialog', { name: 'Add media' });
    await media.getByRole('button', { name: 'Add', exact: true }).click();
    // The dialog has more file inputs, for timelines from other editors.
    await add
      .getByRole('button', { name: 'Upload from this computer' })
      .setInputFiles(fixture('bars.mp4'));
    await expect(add).toBeHidden();
    await project.waitForMedia(1);
    await expect(media.getByRole('button', { name: /^bars\.mp4/ })).toContainText('0:08');

    await media.getByRole('button', { name: 'Add', exact: true }).click();
    const importCard = add.getByRole('button', { name: 'Import card.png' });
    const folder = add.locator('li button.btn-ghost').first();
    // The first view lists the media folders: open them until the file shows.
    for (let depth = 0; depth < 3; depth++) {
      await expect(importCard.or(folder).first()).toBeVisible();
      if (await importCard.isVisible()) break;
      await folder.click();
    }
    await importCard.click();
    await project.waitForMedia(2);
    await page.keyboard.press('Escape');
    await expect(media.getByRole('button', { name: /^card\.png/ })).toBeVisible();

    await page.goto('/');
    const card = page
      .getByRole('article')
      .filter({ has: page.locator(`a[href="${project.path}"]`) });
    // Wait for the card's poster: a project deleted while its frame is being made gets a 500 from the engine.
    await card.scrollIntoViewIfNeeded();
    await expect(card.locator('img')).not.toHaveJSProperty('naturalWidth', 0);
    await card.getByRole('button', { name: `Delete ${name}` }).click();
    await page
      .getByRole('dialog', { name: 'Delete project' })
      .getByRole('button', { name: 'Delete' })
      .click();
    await expect(card).toHaveCount(0);
  }
);

test('the sample project plays and steps through its cut', { tag: '@alone' }, async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Sample project' }).first().click();
  await page.waitForURL(/\/p\//);
  const project = Project.current(page, 'Sample project');
  const player = panel(page, 'Player');
  await expect(player.getByRole('button', { name: 'Play' })).toBeEnabled();

  await player.getByRole('button', { name: 'Play' }).click();
  await expect
    .poll(() => page.getByLabel('The cut').evaluate((v) => (v as HTMLVideoElement).currentTime), {
      timeout: 60_000,
    })
    .toBeGreaterThan(1);
  await page.keyboard.press('k');
  await expect(player.getByRole('button', { name: 'Play' })).toBeVisible();
  await page.keyboard.press('Home');
  // The sample runs at 29.97, so its timecode is drop-frame, with a `;` before the frames as in Final Cut.
  await expect(player.getByText('00:00:00;00', { exact: true })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(player.getByText('00:00:00;01', { exact: true })).toBeVisible();

  await openReview(page);
  await expect(page.getByRole('tab', { name: /Needs review/ })).toBeVisible();
  await expect(panel(page, 'Media').getByRole('listitem')).not.toHaveCount(0);
  await project.remove();
});
