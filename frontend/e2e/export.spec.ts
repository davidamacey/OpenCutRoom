/** The Export page: a file to download, the still, the film, the handoff, and files for other editors. */
import { spawnSync } from 'node:child_process';
import { readFileSync, statSync } from 'node:fs';
import type { Locator, Page, TestInfo } from '@playwright/test';
import { panel } from './support/editor';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** A render of a few seconds, with room for a busy machine. */
const RENDER_MS = 5 * 60_000;

async function download(page: Page, link: Locator, testInfo: TestInfo) {
  const [file] = await Promise.all([page.waitForEvent('download'), link.click()]);
  const path = testInfo.outputPath(file.suggestedFilename());
  await file.saveAs(path);
  return { path, name: file.suggestedFilename() };
}

async function openExport(page: Page, project: Project): Promise<void> {
  await page.goto(`${project.path}/export`);
  await expect(page.getByRole('heading', { level: 2, name: 'Download a file' })).toBeVisible();
}

test('makes an MP4 of a two-second range and downloads it', async ({ page, cut }, testInfo) => {
  test.setTimeout(RENDER_MS + 60_000);
  await openExport(page, cut);
  const section = page.getByRole('region', { name: 'Download a file' });
  await section.getByText('Advanced').click();
  await section.getByLabel('From', { exact: true }).fill('0');
  await section.getByLabel('To', { exact: true }).fill('2');
  await section.getByRole('button', { name: /^Make / }).click();
  await expect(section.getByText('Done', { exact: true })).toBeVisible({ timeout: RENDER_MS });

  const file = await download(
    page,
    section.getByRole('link', { name: 'Download', exact: true }),
    testInfo
  );
  expect(file.name).toMatch(/\.mp4$/);
  expect(statSync(file.path).size).toBeGreaterThan(0);
  const probe = spawnSync(
    'ffprobe',
    ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', file.path],
    { encoding: 'utf8' }
  );
  if (probe.error) {
    testInfo.annotations.push({
      type: 'not checked',
      description: 'no ffprobe: length unmeasured',
    });
  } else {
    expect(Math.abs(Number(probe.stdout.trim()) - 2)).toBeLessThan(0.15);
  }
});

test('the EDL and OTIO downloads carry the project and the open mix', async ({
  page,
  cut,
}, testInfo) => {
  const others = page.getByRole('region', { name: 'Other editors' });
  const title = async (link: string) => {
    const file = await download(page, others.getByRole('link', { name: link }), testInfo);
    const text = readFileSync(file.path, 'utf8');
    return { name: file.name, text };
  };

  await openExport(page, cut);
  const edl = await title('EDL');
  expect(edl.name).toMatch(/\.edl$/);
  expect(edl.text.split(/\r?\n/)[0]).toBe(`TITLE: ${cut.name} - Main`);
  const otio = await title('OTIO');
  expect(otio.name).toMatch(/\.otio$/);
  expect((JSON.parse(otio.text) as { name: string }).name).toBe(`${cut.name} — Main`);

  await page.goto(cut.path);
  await page
    .getByRole('navigation', { name: 'Mixes' })
    .getByRole('button', { name: 'New mix' })
    .click();
  await page.getByRole('menuitem', { name: '9:16 mix' }).click();
  await expect(page.getByRole('region', { name: 'Notifications' })).toContainText('9:16 mix');
  await expect(panel(page, 'Timeline')).toBeVisible();

  await openExport(page, cut);
  await expect(page.getByText(`${cut.name}: the 9:16 mix`)).toBeVisible();
  const vertical = await title('EDL');
  expect(vertical.name).toContain('9_16');
  expect(vertical.text.split(/\r?\n/)[0]).toBe(`TITLE: ${cut.name} - 9:16`);
});

test('saves a still of one frame as a PNG', async ({ page, cut }, testInfo) => {
  await openExport(page, cut);
  const still = page.getByRole('region', { name: 'Still picture (PNG)' });
  await still.getByLabel('At', { exact: true }).fill('1');
  const file = await download(page, still.getByRole('link', { name: 'Save still' }), testInfo);
  expect(file.name).toMatch(/-frame-30\.png$/);
  expect(readFileSync(file.path).subarray(1, 4).toString()).toBe('PNG');
});

test('exports the film and writes the Final Cut handoff folder', async ({ page, cut }) => {
  test.setTimeout(2 * RENDER_MS + 60_000);
  await openExport(page, cut);
  const film = page.getByRole('region', { name: 'Film (MP4)' });
  await expect(film.getByRole('checkbox', { name: 'Send to OpenProcessor' })).toBeDisabled();
  await film.getByRole('button', { name: 'Export film' }).click();
  await expect(film.getByText(/^Saved .+ in the films folder\.$/)).toBeVisible({
    timeout: RENDER_MS,
  });

  const handoff = page.getByRole('region', { name: 'Final Cut handoff' });
  await handoff.getByRole('button', { name: 'Create folder' }).click();
  await expect(handoff.getByText(/^Wrote .+ in the exports folder/)).toBeVisible({
    timeout: RENDER_MS,
  });
});

test('makes films of two mixes of one shape, each its own job', async ({ page, cut }) => {
  test.setTimeout(2 * RENDER_MS + 60_000);
  await page
    .getByRole('navigation', { name: 'Mixes' })
    .getByRole('button', { name: 'New mix' })
    .click();
  await page.getByRole('menuitem', { name: '16:9 mix' }).click();
  await expect(page.getByRole('region', { name: 'Notifications' })).toContainText('16:9 mix');
  await expect(panel(page, 'Timeline')).toBeVisible();

  await openExport(page, cut);
  const film = page.getByRole('region', { name: 'Film (MP4)' });
  await expect(film.getByRole('checkbox', { name: '16:9 (16:9)', exact: true })).toBeChecked();
  await film.getByRole('checkbox', { name: 'Main (16:9)', exact: true }).check();
  await film.getByRole('button', { name: 'Export 2 films', exact: true }).click();
  for (const mix of ['16:9', 'Main']) {
    const job = film.getByRole('group', { name: `Film of ${mix}`, exact: true });
    await expect(job.getByText(/^Saved .+ in the films folder\.$/)).toBeVisible({
      timeout: RENDER_MS,
    });
  }
});

test('sets a mix up for Shorts, with its shape and loudness', async ({ page, cut }) => {
  await openExport(page, cut);
  const platform = page.getByRole('region', { name: 'For a platform' });
  await platform.getByRole('combobox', { name: 'Platform' }).selectOption({ label: 'Shorts' });
  await platform.getByRole('button', { name: 'Set up the Shorts mix', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Notifications' })).toContainText(
    'The 9:16 mix is set up for Shorts.'
  );
  await expect(page.getByText(`${cut.name}: the 9:16 mix`)).toBeVisible();
  const film = page.getByRole('region', { name: 'Film (MP4)' });
  await expect(film.getByRole('checkbox', { name: '9:16 (9:16)', exact: true })).toBeChecked();
  expect((await cut.timeline()).audioEffects).toContainEqual(
    expect.objectContaining({ type: 'loudnorm', params: { i: -14 } })
  );
});

test('OTIO import says why it refuses a file', async ({ page, cut, monitor }, testInfo) => {
  monitor.allow(
    /^http 4\d\d POST \/engine\/api\/projects\/[^/]+\/import\/otio$/,
    'the unchanged file imported below is refused'
  );
  await openExport(page, cut);
  const others = page.getByRole('region', { name: 'Other editors' });
  const input = others.locator('input[accept*=".otio"]');
  await input.setInputFiles({
    name: 'broken.otio',
    mimeType: 'application/json',
    buffer: Buffer.from('not a timeline'),
  });
  await expect(others.getByRole('alert')).toHaveText('That is not an OTIO file.');

  const own = await download(page, others.getByRole('link', { name: 'OTIO' }), testInfo);
  await input.setInputFiles(own.path);
  await expect(others.getByRole('alert')).not.toHaveText('That is not an OTIO file.');
  await expect(others.getByRole('alert')).not.toBeEmpty();
});
