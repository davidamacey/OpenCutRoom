/** The colour grade panel against the real engine: the still while grading, what is saved, and reset. */
import type { Locator, Page } from '@playwright/test';
import { Grade } from '@scarlet/timeline';
import { clipBlock, saved, seek } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

async function openGrade(page: Page, project: Project): Promise<Locator> {
  await seek(page, 2);
  await clipBlock(page, await project.clip('V1')).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Picture', exact: true }).click();
  await inspector.getByText('Colour grade').click();
  return inspector;
}

async function setNumber(inspector: Locator, name: string, value: string): Promise<void> {
  const field = inspector.getByRole('spinbutton', { name, exact: true });
  await field.fill(value);
  await field.press('Enter');
}

const grades = async (project: Project): Promise<Grade[]> =>
  (await project.clip('V1')).effects
    .filter((e) => e.type === 'grade')
    .map((e) => Grade.parse(e.params));

test('draws the graded frame, saves the grade and resets it', async ({ page, cut, monitor }) => {
  // A newer value cancels the preview still in flight.
  monitor.allow(
    /^requestfailed fetch POST \/engine\/api\/projects\/[^/]+\/timeline-pictures net::ERR_ABORTED$/,
    'an outdated preview is cancelled'
  );
  const inspector = await openGrade(page, cut);

  await setNumber(inspector, 'Exposure (stops)', '1');
  await expect(
    inspector.getByRole('img', { name: /^The frame at .* with this grade$/ })
  ).toBeVisible();
  await expect.poll(async () => (await grades(cut))[0]?.exposure).toBe(1);

  await inspector.getByText('Curves', { exact: true }).click();
  await inspector.getByRole('button', { name: 'Add a point' }).click();
  await expect.poll(async () => (await grades(cut))[0]?.curves?.rgb).toEqual([[0.5, 0.5]]);

  await inspector.getByText('Window', { exact: true }).click();
  await inspector.getByRole('checkbox', { name: 'Limit to a window' }).check();
  await expect.poll(async () => (await grades(cut))[0]?.mask?.shape).toBe('ellipse');
  await saved(page);
  // The selection is shown, never saved.
  await inspector.getByRole('checkbox', { name: 'Show what is selected (not saved)' }).check();
  await expect(
    inspector.getByRole('img', { name: /^The frame at .* with this grade$/ })
  ).toBeVisible();
  expect((await grades(cut))[0]?.matte).toBeUndefined();

  await inspector.getByRole('button', { name: 'Reset this correction' }).click();
  await expect.poll(async () => (await grades(cut)).length).toBe(0);
});
