/**
 * Adjustment clips from the button to the exported frames: one grade over two tracks for a marked range, its strength
 * and keys, the edits it takes like any clip, and what the files for other editors say about it. The footage is colour
 * bars, so a grade without saturation turns exactly the pictures it covers grey.
 */
import { readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { makeMediaClip, type AdjustmentClip } from '@scarlet/timeline';
import {
  clipBlock,
  drag,
  inspect,
  openEditor,
  openGroup,
  releaseFocus,
  saved,
  seek,
  setNumber,
  snapOff,
  toolButton,
} from './support/editor';
import {
  colourIn,
  differenceIn,
  download,
  exportFilm,
  frameAt,
  lightIn,
  RENDER_MS,
  shownFrame,
} from './support/film';
import type { Project } from './support/project';
import { expect, test } from './support/test';

/** Colour left in grey pictures after the encoder, and what the bars have at least. */
const [GREY, COLOURFUL] = [8, 120];
/** The same picture encoded twice. */
const SAME = 2;

/** Where a picture at a third of the size lies, inside its edges. */
const small = (x: number) => ({ x: 0.5 + x - 0.14, y: 0.36, width: 0.28, height: 0.28 });
const [LEFT, RIGHT] = [-0.25, 0.25];

/** A small picture over all of the cut, on a track of its own on top. */
const pictureOn = (mediaId: string, name: string, x: number) => ({
  op: 'addTrack',
  track: {
    id: `track_${name}`,
    kind: 'video',
    name,
    clips: [
      makeMediaClip(mediaId, 0, 8, 0, {
        id: `clip_${name}`,
        volume: 0,
        transform: { x, y: 0, scale: 0.33, rotation: 0 },
      } as Parameters<typeof makeMediaClip>[4]),
    ],
  },
});

const adjustments = async (project: Project): Promise<(AdjustmentClip & { on: string })[]> =>
  (await project.timeline()).tracks.flatMap((track) =>
    track.clips.flatMap((clip) => (clip.kind === 'adjustment' ? [{ ...clip, on: track.name }] : []))
  );

/** The adjustment clips as [from, to]. */
const spans = async (project: Project) =>
  (await adjustments(project))
    .map((c) => [c.timelineIn, c.timelineOut].map((t) => Math.round(t * 100) / 100))
    .sort((a, b) => a[0]! - b[0]!);

async function mark(page: Page, from: number, to: number): Promise<void> {
  await seek(page, from);
  await page.keyboard.press('i');
  await seek(page, to);
  await page.keyboard.press('o');
}

/** Press Adjustment and take the colour out of what it covers. */
async function addGrey(page: Page, project: Project): Promise<Locator> {
  await toolButton(page, 'Adjustment').click();
  await expect.poll(async () => (await adjustments(project)).length).toBe(1);
  const inspector = await inspect(page);
  const effects = await openGroup(inspector, 'Colour and picture effects');
  await effects.getByRole('checkbox', { name: 'Colour correction' }).check();
  await setNumber(effects, 'Saturation', '0');
  await expect
    .poll(async () => (await adjustments(project))[0]!.effects[0]?.params.saturation)
    .toBe(0);
  await saved(page);
  return inspector;
}

test('one grade over two tracks changes the pictures under it and nothing else', async ({
  page,
  cut,
}, testInfo) => {
  test.setTimeout(2 * RENDER_MS + 2 * 60_000);
  const { mediaId } = await cut.clip('V1');
  await cut.change([pictureOn(mediaId, 'V2', LEFT)]);
  await openEditor(page, cut);
  await mark(page, 2, 5);
  await addGrey(page, cut);
  expect(await spans(cut)).toEqual([[2, 5]]);
  expect((await adjustments(cut))[0]!.on).toBe('V3');
  await expect(
    clipBlock(page, (await adjustments(cut))[0]!),
    'the clip names its effects'
  ).toHaveAccessibleName(/^Adjustment: .*Colo.*, 3\.00 seconds$/);

  // Seen in the player, under the clip and beside it.
  await seek(page, 3);
  await expect.poll(async () => colourIn(await shownFrame(page))).toBeLessThan(GREY);
  await seek(page, 1);
  await expect.poll(async () => colourIn(await shownFrame(page))).toBeGreaterThan(COLOURFUL);

  // A picture on a track above keeps its colour.
  await cut.change([pictureOn(mediaId, 'V4', RIGHT)]);
  const graded = await exportFilm(page, cut, testInfo);
  const [look] = await adjustments(cut);
  await cut.change([{ op: 'removeClip', clipId: look!.id }]);
  const plain = await exportFilm(page, cut, testInfo);

  for (const time of [1, 1.9, 5.1, 7])
    expect(
      differenceIn(frameAt(graded, time), frameAt(plain, time)),
      `beside it, at ${time} s`
    ).toBeLessThan(SAME);
  for (const time of [2.1, 3.5, 4.9]) {
    const [frame, before] = [frameAt(graded, time), frameAt(plain, time)];
    for (const area of [small(LEFT), { x: 0, y: 0, width: 1, height: 0.25 }]) {
      expect(colourIn(before, area)).toBeGreaterThan(COLOURFUL);
      expect(colourIn(frame, area), `under it, at ${time} s`).toBeLessThan(GREY);
    }
    expect(differenceIn(frame, before, small(RIGHT)), `above it, at ${time} s`).toBeLessThan(SAME);
  }
});

test('its strength can be set and keyed, and switching it off shows the pictures as they are', async ({
  page,
  cut,
}, testInfo) => {
  test.setTimeout(2 * RENDER_MS + 2 * 60_000);
  await mark(page, 1, 7);
  const inspector = await addGrey(page, cut);
  const strength = await openGroup(inspector, 'Strength and blend');
  await seek(page, 2);
  await setNumber(strength, 'Strength key at the playhead (% of the strength)', '0');
  await expect.poll(async () => (await adjustments(cut))[0]!.opacityKeyframes?.length).toBe(1);
  await saved(page);
  await seek(page, 6);
  await setNumber(strength, 'Strength key at the playhead (% of the strength)', '100');
  await expect.poll(async () => (await adjustments(cut))[0]!.opacityKeyframes?.length).toBe(2);
  await saved(page);

  const film = await exportFilm(page, cut, testInfo);
  const colour = [1.5, 4, 6.5].map((time) => colourIn(frameAt(film, time)));
  expect(colour[0], 'before the first key').toBeGreaterThan(COLOURFUL);
  expect(colour[1]! / colour[0]!, 'halfway between the keys').toBeGreaterThan(0.35);
  expect(colour[1]! / colour[0]!, 'halfway between the keys').toBeLessThan(0.65);
  expect(colour[2], 'after the last key').toBeLessThan(GREY);

  await openEditor(page, cut);
  await clipBlock(page, (await adjustments(cut))[0]!).click();
  await (await inspect(page)).getByRole('checkbox', { name: 'Clip is on' }).uncheck();
  await expect.poll(async () => (await adjustments(cut))[0]!.enabled).toBe(false);
  await saved(page);
  await seek(page, 6);
  await expect.poll(async () => colourIn(await shownFrame(page))).toBeGreaterThan(COLOURFUL);
});

test('it moves, masks and blends the pictures under it as one', async ({ page, cut }, testInfo) => {
  test.setTimeout(3 * RENDER_MS + 2 * 60_000);
  const { mediaId } = await cut.clip('V1');
  await cut.change([pictureOn(mediaId, 'V2', LEFT)]);
  const plain = await exportFilm(page, cut, testInfo);
  await openEditor(page, cut);
  await mark(page, 2, 5);
  await toolButton(page, 'Adjustment').click();
  await expect.poll(async () => (await adjustments(cut)).length).toBe(1);
  await saved(page);
  const inspector = await inspect(page);
  const look = async () => (await adjustments(cut))[0]!;

  // Half the size: both tracks shrink about the middle, and black is left around them.
  await setNumber(await openGroup(inspector, 'Position and crop'), 'Size', '0.5');
  await expect.poll(async () => (await look()).transform?.scale).toBe(0.5);
  await saved(page);
  await expect(clipBlock(page, await look())).toHaveAccessibleName(/^Adjustment: Transform, /);
  const half = await exportFilm(page, cut, testInfo);
  const [frame, before] = [frameAt(half, 3.5), frameAt(plain, 3.5)];
  expect(lightIn(frame, { x: 0, y: 0, width: 1, height: 0.2 }), 'around it').toBeLessThan(30);
  // Its middle half is the plain picture: 1.5 here, and 29 when it lies one percent aside.
  const middle = frameAt(half, 3.5, { x: 0.25, y: 0.25, width: 0.5, height: 0.5 });
  expect(differenceIn(middle, before), 'both tracks at half size').toBeLessThan(4);
  for (const time of [1.9, 5.1])
    expect(differenceIn(frameAt(half, time), frameAt(plain, time))).toBeLessThan(SAME);

  // A circle on the small picture's grey box, multiplied with what is there: half as bright inside, unchanged outside.
  await openEditor(page, cut);
  await clipBlock(page, await look()).click();
  const again = await inspect(page);
  await setNumber(await openGroup(again, 'Position and crop'), 'Size', '1');
  await expect.poll(async () => (await look()).transform?.scale).toBe(1);
  const blend = await openGroup(again, 'Strength and blend');
  await blend.getByRole('combobox', { name: 'Blend' }).selectOption('multiply');
  await expect.poll(async () => (await look()).blendMode).toBe('multiply');
  const mask = await openGroup(again, 'Mask');
  await mask.getByRole('combobox', { name: 'Shape' }).selectOption('circle');
  await setNumber(mask, 'Centre across', '0.25');
  await setNumber(mask, 'Centre down', '0.85');
  await setNumber(mask, 'Radius', '0.1');
  await expect
    .poll(async () => (await look()).mask)
    .toMatchObject({ centerX: 0.25, centerY: 0.85, radius: 0.1 });
  await saved(page);
  const masked = frameAt(await exportFilm(page, cut, testInfo), 3.5);
  const inside = { x: 0.22, y: 0.8, width: 0.06, height: 0.1 };
  const share = lightIn(masked, inside) / lightIn(before, inside);
  expect(share, 'inside the mask').toBeGreaterThan(0.4);
  expect(share, 'inside the mask').toBeLessThan(0.6);
  for (const outside of [
    { x: 0, y: 0, width: 1, height: 0.6 },
    { x: 0.5, y: 0.6, width: 0.5, height: 0.4 },
  ])
    expect(differenceIn(masked, before, outside), 'outside the mask').toBeLessThan(SAME);
});

test('it is moved, trimmed, split and deleted like a clip, each one undo', async ({
  page,
  cut,
}) => {
  await seek(page, 1);
  await page.keyboard.press('Escape');
  await toolButton(page, 'Adjustment').click();
  // Neither a range nor a clip: five seconds from the playhead.
  await expect.poll(() => spans(cut)).toEqual([[1, 6]]);
  await saved(page);
  await snapOff(page);

  const undo = async (back: number[][]) => {
    await toolButton(page, 'Undo').click();
    await expect.poll(() => spans(cut)).toEqual(back);
    await saved(page);
  };
  const only = async () => (await adjustments(cut))[0]!;
  const near = (from: number, to: number) => async () => {
    const [[start, end] = [NaN, NaN]] = await spans(cut);
    return Math.abs(start! - from) < 0.15 && Math.abs(end! - to) < 0.15;
  };

  await drag(page, await only(), 'body', 1);
  await expect.poll(near(2, 7)).toBe(true);
  await undo([[1, 6]]);
  await drag(page, await only(), 'tail', -2);
  await expect.poll(near(1, 4)).toBe(true);
  await undo([[1, 6]]);

  // Selected, it is the one that is split; the footage under it stays whole.
  await clipBlock(page, await only()).click();
  await seek(page, 3);
  await toolButton(page, 'Split').click();
  await expect
    .poll(() => spans(cut))
    .toEqual([
      [1, 3],
      [3, 6],
    ]);
  expect(await cut.clips('V1')).toHaveLength(1);
  await undo([[1, 6]]);

  // Not selected, the footage is.
  await releaseFocus(page);
  await page.keyboard.press('Escape');
  await toolButton(page, 'Split').click();
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);
  expect(await spans(cut)).toEqual([[1, 6]]);
  await undo([[1, 6]]);
  expect(await cut.clips('V1')).toHaveLength(1);

  // Cutting a stretch out under it leaves one clip, as much shorter.
  await mark(page, 2, 4);
  await toolButton(page, 'Ripple delete').click();
  await expect.poll(() => spans(cut)).toEqual([[1, 4]]);
  await undo([[1, 6]]);

  await clipBlock(page, await only()).click();
  await toolButton(page, 'Delete').click();
  await expect.poll(() => spans(cut)).toEqual([]);
  await undo([[1, 6]]);
});

test('it covers the clips selected, and says so where there is no picture', async ({
  page,
  cut,
}) => {
  await clipBlock(page, await cut.clip('V1')).click();
  await toolButton(page, 'Adjustment').click();
  await expect.poll(() => spans(cut)).toEqual([[0, 8]]);
  await saved(page);
  await toolButton(page, 'Undo').click();
  await expect.poll(() => spans(cut)).toEqual([]);
  await saved(page);
  await releaseFocus(page);
  await page.keyboard.press('Escape');
  await page.keyboard.press('End');
  await toolButton(page, 'Adjustment').click();
  await expect(page.getByRole('region', { name: 'Notifications' })).toContainText(
    'There is no picture there to adjust.'
  );
  expect(await spans(cut)).toEqual([]);
});

test('the files for other editors leave it out and say so', async ({ page, cut }, testInfo) => {
  await mark(page, 2, 5);
  await addGrey(page, cut);
  await page.goto(`${cut.path}/export`);
  const others = page.getByRole('region', { name: 'Other editors' });
  await expect(others).toContainText(
    'Left out of both, and of the Final Cut folder: 1 adjustment clip.'
  );
  const edl = await download(others.getByRole('link', { name: 'EDL' }), testInfo);
  expect(readFileSync(edl, 'utf8')).toMatch(/adjustment clips, on V2/);
  const otio = await download(others.getByRole('link', { name: 'OTIO' }), testInfo);
  const text = readFileSync(otio, 'utf8');
  expect(text.match(/"OTIO_SCHEMA":\s*"Clip\.\d"/g)).toHaveLength(2);
});
