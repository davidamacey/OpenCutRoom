/** The Clip tab: level, fades, opacity keys, and every effect switched on and off. */
import type { Locator, Page } from '@playwright/test';
import { clipBlock, saved, seek } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

async function inspect(page: Page, project: Project, tab: string): Promise<Locator> {
  await clipBlock(page, await project.clip('V1')).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: tab, exact: true }).click();
  return inspector;
}

async function setNumber(inspector: Locator, name: string, value: string): Promise<void> {
  const field = inspector.getByRole('spinbutton', { name, exact: true });
  await field.fill(value);
  await field.press('Enter');
}

/** Tick each effect the list offers, check it is saved on the clip, and take it off again. */
async function switchEach(page: Page, project: Project, inspector: Locator): Promise<void> {
  const rows = inspector.locator('[data-effect]');
  await expect(rows.first()).toBeVisible();
  const types = await rows.evaluateAll((all) =>
    all.map((e) => e.getAttribute('data-effect') ?? '')
  );
  const on = async (type: string) =>
    (await project.clip('V1')).effects.some((e) => e.type === type && e.enabled);
  for (const type of types) {
    const box = inspector.locator(`[data-effect="${type}"]`).getByRole('checkbox').first();
    await box.check();
    await expect.poll(() => on(type), { message: `${type} is saved on` }).toBe(true);
    await saved(page);
    await box.uncheck();
    await expect.poll(() => on(type), { message: `${type} is saved off` }).toBe(false);
    await saved(page);
  }
}

test('every part of the inspector opens', async ({ page, cut }) => {
  const inspector = await inspect(page, cut, 'Sound');
  for (const name of ['Sound', 'Picture', 'Transition', 'Captions']) {
    const tab = inspector.getByRole('tab', { name, exact: true });
    await tab.click();
    await expect(tab).toHaveAttribute('aria-selected', 'true');
    await expect(inspector.getByRole('tabpanel')).not.toBeEmpty();
  }
});

test('sets the volume, mutes, and fades the sound', async ({ page, cut }) => {
  const inspector = await inspect(page, cut, 'Sound');
  const clip = () => cut.clip('V1');

  await setNumber(inspector, 'Volume (dB)', '-6');
  await expect.poll(async () => (await clip()).volume).toBeCloseTo(0.501, 2);
  const mute = inspector.getByRole('checkbox', { name: 'Mute', exact: true });
  await mute.check();
  await expect.poll(async () => (await clip()).volume).toBe(0);
  await saved(page);
  await mute.uncheck();
  await expect.poll(async () => (await clip()).volume).toBeGreaterThan(0);

  await setNumber(inspector, 'Fade in (s)', '1');
  await expect.poll(async () => (await clip()).audioFadeIn).toBe(1);
  await setNumber(inspector, 'Fade out (s)', '1');
  await expect.poll(async () => (await clip()).audioFadeOut).toBe(1);
});

test('keys the opacity at the playhead and fades the picture', async ({ page, cut }) => {
  await seek(page, 2);
  const inspector = await inspect(page, cut, 'Picture');
  await inspector.getByText('Opacity, blend and fades').click();
  const keys = async () => (await cut.clip('V1')).opacityKeyframes?.length ?? 0;

  await inspector.getByRole('button', { name: 'Add an opacity key here' }).click();
  await expect.poll(keys).toBe(1);
  await expect(clipBlock(page, await cut.clip('V1'))).toHaveAccessibleName(/, 1 opacity key$/);
  await seek(page, 6);
  await setNumber(inspector, 'Opacity key at the playhead (% of the opacity)', '50');
  await expect.poll(keys).toBe(2);
  await inspector.getByRole('button', { name: 'Remove all opacity keys' }).click();
  await expect.poll(keys).toBe(0);

  await setNumber(inspector, 'Picture fade in (s)', '1');
  await expect.poll(async () => (await cut.clip('V1')).videoFadeIn).toBe(1);
  await setNumber(inspector, 'Picture fade out (s)', '1');
  await expect.poll(async () => (await cut.clip('V1')).videoFadeOut).toBe(1);
});

test('every sound effect switches on and off', async ({ page, cut }) => {
  await switchEach(page, cut, await inspect(page, cut, 'Sound'));
});

test('every picture effect switches on and off', async ({ page, cut }) => {
  const inspector = await inspect(page, cut, 'Picture');
  await inspector.getByText('Colour and picture effects').click();
  await switchEach(page, cut, inspector);
});
