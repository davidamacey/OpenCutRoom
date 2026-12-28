/**
 * AI masks against a stand-in mask service (support/masks.ts): click the subject, mask it, cut it out, undo, mask
 * again and export the film with the subject as a hole; and what the page does when the service is busy or stops
 * early. The stand-in's subject is an ellipse that moves right as the file plays.
 */
import { spawnSync } from 'node:child_process';
import type { Locator, Page, TestInfo } from '@playwright/test';
import type { MediaClip } from '@scarlet/timeline';
import { clipBlock, openEditor, openReview, panel, saved, toolButton } from './support/editor';
import { fixture } from './support/env';
import { ellipseAt, maskStandIn, withMasks, type MaskStandIn } from './support/masks';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** What the page calls its controls. The inspector's ones are inside the group. */
const UI = {
  group: 'Subject mask',
  pick: 'Pick on the picture',
  mask: 'Mask',
  cutOut: 'Cut out',
  invert: 'Invert',
  keep: 'Keep',
};

/** Where the subject is clicked, 0 to 1 of the picture. */
const CLICK = { x: 0.3, y: 0.5 };
/** Following a clip and making its mask video, on a busy machine. */
const JOB_MS = 4 * 60_000;
const RENDER_MS = 5 * 60_000;

const subjectMask = async (project: Project) => (await project.clip('V1')).subjectMask;

/** Select the clip and open its subject mask controls. */
async function subjectGroup(page: Page, project: Project): Promise<Locator> {
  const clip: MediaClip = await project.clip('V1');
  await clipBlock(page, clip).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Picture', exact: true }).click();
  const group = inspector
    .locator('details')
    .filter({ has: page.locator('summary', { hasText: UI.group }) });
  await expect(group).toBeVisible();
  if ((await group.getAttribute('open')) === null) await group.locator('summary').click();
  return group;
}

/** Click the programme's picture, which lies letterboxed (16:9) in the player. */
async function clickPicture(page: Page, at: { x: number; y: number }): Promise<void> {
  const box = await panel(page, 'Player').getByLabel('The cut', { exact: true }).boundingBox();
  if (!box) throw new Error('the programme monitor is not on screen');
  const width = Math.min(box.width, (box.height * 16) / 9);
  const height = (width * 9) / 16;
  await page.mouse.click(
    box.x + (box.width - width) / 2 + at.x * width,
    box.y + (box.height - height) / 2 + at.y * height
  );
}

/** Click the subject and wait for the service to have been asked what is there. */
async function pick(page: Page, stand: MaskStandIn, group: Locator): Promise<void> {
  const before = stand.asked.find.length;
  const button = group.getByRole('button', { name: UI.pick, exact: true });
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click();
  await clickPicture(page, CLICK);
  await expect.poll(() => stand.asked.find.length).toBeGreaterThan(before);
  const point = stand.asked.find.at(-1)!.subjects[0]!.prompt.points?.[0];
  expect(point?.keep).toBe(true);
  expect(point!.x).toBeCloseTo(CLICK.x, 1);
  expect(point!.y).toBeCloseTo(CLICK.y, 1);
}

/** Pick the subject and ask for its mask, to cut it out. */
async function askForMask(page: Page, project: Project, stand: MaskStandIn): Promise<void> {
  const group = await subjectGroup(page, project);
  await pick(page, stand, group);
  await group.getByRole('radio', { name: UI.cutOut, exact: true }).check();
  await group.getByRole('button', { name: UI.mask, exact: true }).click();
}

/** Ask for the mask and keep the change it proposes. */
async function maskAndKeep(page: Page, project: Project, stand: MaskStandIn): Promise<void> {
  await askForMask(page, project, stand);
  await openReview(page);
  await panel(page, 'Review')
    .getByRole('button', { name: UI.keep, exact: true })
    .click({ timeout: JOB_MS });
  await expect.poll(() => subjectMask(project)).toMatchObject({ use: 'cutout' });
  await saved(page);
  const { mediaId } = (await subjectMask(project))!;
  expect((await project.media()).map((m) => m.id)).toContain(mediaId);
}

/** Make an MP4 of the first three seconds on the Export page and download it. */
async function exportFilm(page: Page, project: Project, testInfo: TestInfo): Promise<string> {
  await page.goto(`${project.path}/export`);
  const section = page.getByRole('region', { name: 'Download a file' });
  await section.getByText('Advanced').click();
  await section.getByLabel('From', { exact: true }).fill('0');
  await section.getByLabel('To', { exact: true }).fill('3');
  await section.getByRole('button', { name: /^Make / }).click();
  await expect(section.getByText('Done', { exact: true })).toBeVisible({ timeout: RENDER_MS });
  const [file] = await Promise.all([
    page.waitForEvent('download'),
    section.getByRole('link', { name: 'Download', exact: true }).click(),
  ]);
  const path = testInfo.outputPath(file.suggestedFilename());
  await file.saveAs(path);
  return path;
}

const [WIDE, HIGH] = [160, 90];

/** The frame of a video at a time, small, three bytes a pixel. */
function frameAt(path: string, time: number): Buffer {
  const run = spawnSync(
    'ffmpeg',
    [
      ['-v', 'error', '-ss', String(time), '-i', path, '-frames:v', '1'],
      ['-vf', `scale=${WIDE}:${HIGH}`, '-pix_fmt', 'rgb24', '-f', 'rawvideo', '-'],
    ].flat()
  );
  expect(run.status, String(run.error ?? run.stderr)).toBe(0);
  expect(run.stdout.length).toBe(WIDE * HIGH * 3);
  return run.stdout;
}

/**
 * The film's frame is black inside the ellipse and shows the picture around it. Judged only where the file itself is
 * bright, and away from the ellipse's edge.
 */
function expectHole(film: string, time: number, ellipse: ReturnType<typeof ellipseAt>): void {
  const [made, file] = [frameAt(film, time), frameAt(fixture('bars.mp4'), time)];
  const brightest = (frame: Buffer, at: number) => Math.max(...frame.subarray(at, at + 3));
  const hole = { pixels: 0, right: 0 };
  const around = { pixels: 0, right: 0 };
  for (let y = 0; y < HIGH; y++)
    for (let x = 0; x < WIDE; x++) {
      const at = (y * WIDE + x) * 3;
      if (brightest(file, at) <= 150) continue;
      const from = Math.hypot(
        ((x + 0.5) / WIDE - ellipse.cx) / ellipse.rx,
        ((y + 0.5) / HIGH - ellipse.cy) / ellipse.ry
      );
      if (from < 0.85) {
        hole.pixels++;
        if (brightest(made, at) < 40) hole.right++;
      } else if (from > 1.15) {
        around.pixels++;
        if (brightest(made, at) > 100) around.right++;
      }
    }
  expect(hole.pixels, 'pixels judged inside').toBeGreaterThan(500);
  expect(around.pixels, 'pixels judged around').toBeGreaterThan(5000);
  expect(hole.right / hole.pixels, `black inside the ellipse at ${time} s`).toBeGreaterThan(0.97);
  expect(around.right / around.pixels, `picture around it at ${time} s`).toBeGreaterThan(0.97);
}

test('a clicked subject is masked, cut out, undone, masked again and in the film', async ({
  page,
  cut,
}, testInfo) => {
  test.setTimeout(2 * JOB_MS + RENDER_MS + 2 * 60_000);
  const stand = maskStandIn();
  await withMasks(page, stand, async () => {
    // Again, so the page learns that there is a mask service now.
    await openEditor(page, cut);
    await maskAndKeep(page, cut, stand);

    await toolButton(page, 'Undo').click();
    await expect.poll(() => subjectMask(cut)).toBeUndefined();
    await saved(page);

    await maskAndKeep(page, cut, stand);
    const group = await subjectGroup(page, cut);
    await group.getByRole('checkbox', { name: UI.invert, exact: true }).check();
    await expect.poll(async () => (await subjectMask(cut))?.invert).toBe(true);
    await saved(page);

    const { range, subjects } = stand.asked.follow.at(-1)!;
    expect(range).toMatchObject({ start_us: 0, direction: 'both' });
    expect(range.end_us).toBeGreaterThan(7_900_000);
    const { prompts } = subjects[0]!;
    const film = await exportFilm(page, cut, testInfo);
    // Two times, between which the ellipse moves further than the margin: a mask that stood still would fail.
    for (const time of [0.5, 2.5]) expectHole(film, time, ellipseAt(prompts, time * 1e6));
  });
});

test('a busy mask service is said on the page', async ({ page, cut, monitor }) => {
  monitor.allow(
    /^http 429 POST \/api\/projects\/[^/]+\/masks\/find$/,
    'the stand-in is busy in this test'
  );
  const stand = maskStandIn();
  stand.mode = 'busy';
  await withMasks(page, stand, async () => {
    await openEditor(page, cut);
    const group = await subjectGroup(page, cut);
    await group.getByRole('button', { name: UI.pick, exact: true }).click();
    await clickPicture(page, CLICK);
    await expect(page.getByText(/The mask service is busy/).first()).toBeVisible();
    expect(await subjectMask(cut)).toBeUndefined();
  });
});

test('a follow that stops early is said, and puts no mask on the clip', async ({ page, cut }) => {
  test.setTimeout(JOB_MS + 60_000);
  const stand = maskStandIn();
  stand.mode = 'cut_short';
  await withMasks(page, stand, async () => {
    await openEditor(page, cut);
    await askForMask(page, cut, stand);
    await expect(page.getByText(/followed only up to/).first()).toBeVisible({ timeout: JOB_MS });
    expect(await subjectMask(cut)).toBeUndefined();
    expect(await cut.media()).toHaveLength(1);
    await saved(page);
  });
});
