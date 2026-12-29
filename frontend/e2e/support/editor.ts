// The editor's panels, and the few gestures the specs repeat: open a project, place a file, move the playhead and
// drag a clip or one of its edges.
import { expect, type Locator, type Page } from '@playwright/test';
import { clipDuration, type Clip } from '@scarlet/timeline';
import type { Project } from './project';

export const panel = (page: Page, name: 'Media' | 'Player' | 'Review' | 'Timeline'): Locator =>
  page.getByRole('region', { name, exact: true });

export const lane = (page: Page, name: string): Locator =>
  panel(page, 'Timeline').getByRole('group', { name, exact: true });

export const clipBlock = (page: Page, clip: { id: string }): Locator =>
  panel(page, 'Timeline').locator(`button[data-clip="${clip.id}"]`);

export const toolButton = (page: Page, name: string): Locator =>
  panel(page, 'Timeline').getByRole('button', { name, exact: true });

/** Wait until the timeline has saved what was last done to it. */
export async function saved(page: Page): Promise<void> {
  await expect(panel(page, 'Timeline')).not.toHaveAttribute('aria-busy', 'true');
}

/** The inspector on what is selected, open at one of its tabs. */
export async function inspect(page: Page, tab = 'Picture'): Promise<Locator> {
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: tab, exact: true }).click();
  return inspector;
}

/** One of the inspector's groups, unfolded. */
export async function openGroup(inspector: Locator, title: string): Promise<Locator> {
  const heading = inspector.page().locator('summary').getByText(title, { exact: true });
  const group = inspector.locator('details').filter({ has: heading });
  await expect(group).toBeVisible();
  if ((await group.getAttribute('open')) === null) await group.locator('summary').first().click();
  return group;
}

/** Type a number into one of the inspector's fields. */
export async function setNumber(within: Locator, name: string, value: string): Promise<void> {
  const field = within.getByRole('spinbutton', { name, exact: true });
  await field.fill(value);
  await field.press('Enter');
}

/** The playhead's timecode, as the player shows it. */
export const playhead = (page: Page): Locator =>
  panel(page, 'Player').getByTitle(/^Go to timecode/);

/** Show the Review panel, a tab beside the player. */
export async function openReview(page: Page): Promise<void> {
  await page.getByRole('tab', { name: /^Review/ }).click();
}

export async function openEditor(page: Page, project: Project): Promise<void> {
  await page.goto(project.path);
  await expect(lane(page, 'V1')).toBeVisible();
}

/** Open a file of the bin in the source monitor. */
export async function openSource(page: Page, name: string): Promise<Locator> {
  await panel(page, 'Media')
    .getByRole('button', { name: new RegExp(name.replace('.', '\\.')) })
    .first()
    .click();
  const monitor = page.getByRole('toolbar', { name: 'Source marks and placing' });
  await expect(monitor).toBeVisible();
  return monitor;
}

export async function closeSource(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Close the source monitor' }).click();
}

/** Append a file of the bin to the end of its track, through the source monitor. */
export async function append(
  page: Page,
  project: Project,
  name: string,
  track = 'V1'
): Promise<void> {
  const before = (await project.clips(track)).length;
  const monitor = await openSource(page, name);
  await monitor.getByRole('button', { name: /^Append/ }).click();
  await expect.poll(async () => (await project.clips(track)).length).toBe(before + 1);
  await closeSource(page);
  await saved(page);
}

/** Take the focus off whatever was clicked last, so the next key goes to the editor. */
export async function releaseFocus(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

/** Put the playhead on a whole second, with the player's own keys (independent of the zoom). */
export async function seek(page: Page, seconds: number): Promise<void> {
  await releaseFocus(page);
  await page.keyboard.press('Home');
  for (let i = 0; i < seconds; i++) await page.keyboard.press('Shift+ArrowRight');
}

/** Snapping off, so a drag lands where it was dragged to. */
export async function snapOff(page: Page): Promise<void> {
  const snap = toolButton(page, 'Snap');
  if ((await snap.getAttribute('aria-pressed')) === 'true') await snap.click();
  await expect(snap).toHaveAttribute('aria-pressed', 'false');
}

async function dragBy(page: Page, from: { x: number; y: number }, dx: number): Promise<void> {
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + dx / 2, from.y, { steps: 5 });
  await page.mouse.move(from.x + dx, from.y, { steps: 5 });
  await page.mouse.up();
}

/** Drag a clip's edge or body by a length of the cut; negative is to the left. */
export async function drag(
  page: Page,
  clip: Clip,
  part: 'head' | 'tail' | 'body',
  seconds: number
): Promise<void> {
  const block = clipBlock(page, clip);
  const whole = await block.boundingBox();
  const target = part === 'body' ? block : block.locator(`[data-edge="${part}"]`);
  const box = await target.boundingBox();
  if (!whole || !box) throw new Error(`the clip ${clip.id} is not on screen`);
  const pixels = (whole.width / clipDuration(clip)) * seconds;
  await dragBy(page, { x: box.x + box.width / 2, y: box.y + box.height / 2 }, pixels);
  await saved(page);
}
