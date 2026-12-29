/**
 * Compound clips from the button to the exported film: several clips made into one that looks and sounds the same,
 * edited inside, given a look, a speed and a transition as one clip, copied, nested, taken apart, and written for
 * other editors.
 */
import { readFileSync } from 'node:fs';
import type { Locator, Page } from '@playwright/test';
import { makeMediaClip, type MediaClip } from '@scarlet/timeline';
import {
  clipBlock,
  inspect,
  lane,
  openEditor,
  openGroup,
  panel,
  playhead,
  releaseFocus,
  saved,
  seek,
  setNumber,
  toolButton,
} from './support/editor';
import {
  colourIn,
  differenceIn,
  download,
  exportFilm,
  frameAt,
  levelOf,
  lightIn,
  RENDER_MS,
  shownFrame,
  soundDifference,
  soundOf,
} from './support/film';
import type { Project } from './support/project';
import { expect, test as base } from './support/test';

/** The same picture encoded twice. */
const SAME = 2;
/** Where the small picture lies, inside its edges. */
const INSET = { x: 0.11, y: 0.36, width: 0.28, height: 0.28 };

/**
 * Three shots on V1, cut at 3 and 6 seconds and 8 long, with a small picture over 4 to 6 and clicks from 3 on.
 * What is put in the compound clip starts at 3, so its clock is not the video's.
 */
const test = base.extend<{ scene: Project }>({
  scene: async ({ page, project }, use) => {
    await project.upload('bars.mp4');
    await project.upload('clicks.m4a');
    const media = await project.media();
    const [bars, clicks] = ['bars.mp4', 'clicks.m4a'].map(
      (name) => media.find((m) => m.name === name)!.id
    ) as [string, string];
    const [v1, a1] = [await project.track('V1'), await project.track('A1')];
    const inset = {
      transform: { x: -0.25, y: 0, scale: 0.33, rotation: 0 },
      volume: 0,
    } as Parameters<typeof makeMediaClip>[4];
    await project.change([
      {
        op: 'addTrack',
        track: {
          id: 'track_inset',
          kind: 'video',
          name: 'V2',
          clips: [makeMediaClip(bars, 0, 2, 4, { id: 'inset', ...inset })],
        },
      },
      { op: 'addClip', trackId: v1.id, clip: makeMediaClip(bars, 0, 3, 0, { id: 'first' }) },
      { op: 'addClip', trackId: v1.id, clip: makeMediaClip(bars, 5, 8, 3, { id: 'second' }) },
      { op: 'addClip', trackId: v1.id, clip: makeMediaClip(bars, 1, 3, 6, { id: 'third' }) },
      { op: 'addClip', trackId: a1.id, clip: makeMediaClip(clicks, 2, 7, 3, { id: 'clicks' }) },
    ]);
    await openEditor(page, project);
    await use(project);
  },
});

const PARTS = ['second', 'third', 'inset', 'clicks'];

const block = (page: Page, id: string): Locator => clipBlock(page, { id });
const bar = (page: Page): Locator => page.getByRole('navigation', { name: 'Open compound clip' });
const notices = (page: Page): Locator => page.getByRole('region', { name: 'Notifications' });

/** Columns of a clip's waveform drawn taller than the one pixel silence gets. */
const waveformRise = (clip: Locator): Promise<number> =>
  clip.locator('canvas').evaluateAll((all) =>
    (all as HTMLCanvasElement[]).reduce((sum, canvas) => {
      const { data } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height);
      let tall = 0;
      for (let x = 0; x < canvas.width; x++) {
        let drawn = 0;
        for (let y = 0; y < canvas.height; y++) if (data[(y * canvas.width + x) * 4 + 3]) drawn++;
        if (drawn > 2) tall++;
      }
      return sum + tall;
    }, 0)
  );

async function choose(page: Page, ids: string[]): Promise<void> {
  await releaseFocus(page);
  await page.keyboard.press('Escape');
  for (const [i, id] of ids.entries())
    await block(page, id).click({ modifiers: i ? ['Shift'] : [] });
  for (const id of ids) await expect(block(page, id)).toHaveAttribute('aria-pressed', 'true');
}

const compoundClips = async (project: Project): Promise<MediaClip[]> =>
  (await project.timeline()).tracks.flatMap((t) =>
    t.clips.filter((c): c is MediaClip => c.kind === 'media' && c.mediaId.startsWith('compound_'))
  );

/** Every clip as [track, id, start, first second played], for comparing two states of the cut. */
const layout = async (project: Project) =>
  (await project.timeline()).tracks
    .flatMap((t) =>
      t.clips.flatMap((c) => (c.kind === 'media' ? [[t.name, c.id, c.timelineIn, c.sourceIn]] : []))
    )
    .sort();

async function make(page: Page, project: Project, ids = PARTS): Promise<MediaClip> {
  const before = (await project.timeline()).compounds?.length ?? 0;
  await choose(page, ids);
  await toolButton(page, 'Compound').click();
  await expect.poll(async () => (await project.timeline()).compounds?.length ?? 0).toBe(before + 1);
  await saved(page);
  const id = (await project.timeline()).compounds!.at(-1)!.id;
  return (await compoundClips(project)).find((c) => c.mediaId === id)!;
}

test('making one leaves the picture and the sound as they were, and undo and taking apart give the clips back', async ({
  page,
  scene,
}, testInfo) => {
  test.setTimeout(3 * RENDER_MS + 2 * 60_000);
  const before = await layout(scene);
  const plain = await exportFilm(page, scene, testInfo);
  await openEditor(page, scene);

  const one = await make(page, scene);
  expect(one).toMatchObject({ timelineIn: 3, sourceIn: 0, sourceOut: 5 });
  await expect(block(page, one.id)).toHaveAccessibleName(
    /^Compound clip, compound clip, 5\.00 seconds/
  );
  await expect(block(page, one.id)).toHaveAttribute('aria-pressed', 'true');
  await expect(block(page, 'second')).toHaveCount(0);
  // Its sound is drawn on it: more than the flat line of silence.
  await expect.poll(() => waveformRise(block(page, one.id))).toBeGreaterThan(0);
  const made = await exportFilm(page, scene, testInfo);
  for (const time of [1, 2.9, 3.1, 4.5, 5.9, 6.1, 7.8])
    expect(differenceIn(frameAt(plain, time), frameAt(made, time)), `at ${time} s`).toBeLessThan(
      SAME
    );
  expect(soundDifference(soundOf(plain), soundOf(made))).toBeLessThan(0.05);

  await openEditor(page, scene);
  await toolButton(page, 'Undo').click();
  await expect.poll(() => layout(scene)).toEqual(before);
  await saved(page);
  await toolButton(page, 'Redo').click();
  await expect.poll(async () => (await compoundClips(scene)).length).toBe(1);
  await saved(page);

  await block(page, one.id).click();
  await toolButton(page, 'Take apart').click();
  await expect.poll(() => layout(scene)).toEqual(before);
  expect((await scene.timeline()).compounds ?? []).toEqual([]);
  await saved(page);
  for (const id of PARTS) await expect(block(page, id)).toHaveAttribute('aria-pressed', 'true');
});

test('it opens at the moment under the playhead, an edit inside shows outside, and going back returns', async ({
  page,
  scene,
}, testInfo) => {
  test.setTimeout(2 * RENDER_MS + 2 * 60_000);
  const one = await make(page, scene);
  const plain = await exportFilm(page, scene, testInfo);
  await openEditor(page, scene);
  await block(page, one.id).click();
  await seek(page, 5);
  await expect(playhead(page)).toHaveText('00:00:05:00');
  await toolButton(page, 'Open').click();
  await expect(bar(page)).toContainText('Edits here change the clip that plays it.');
  await expect(playhead(page)).toHaveText('00:00:02:00');
  await expect(block(page, 'inset')).toBeVisible();
  await expect(block(page, 'first')).toHaveCount(0);
  await expect
    .poll(async () => differenceIn(await shownFrame(page), frameAt(plain, 5)))
    .toBeLessThan(12);

  await block(page, 'inset').click();
  await toolButton(page, 'Delete').click();
  await expect(block(page, 'inset')).toHaveCount(0);
  await saved(page);
  expect(await compoundClips(scene)).toMatchObject([{ id: one.id, timelineIn: 3, sourceOut: 5 }]);
  await toolButton(page, 'Undo').click();
  await expect(block(page, 'inset')).toBeVisible();
  await expect(bar(page), 'undo leaves it open').toBeVisible();
  await saved(page);
  await toolButton(page, 'Redo').click();
  await expect(block(page, 'inset')).toHaveCount(0);
  await saved(page);

  await seek(page, 4);
  await bar(page).getByRole('button', { name: 'Back' }).click();
  await expect(bar(page)).toHaveCount(0);
  await expect(playhead(page)).toHaveText('00:00:07:00');
  await expect(block(page, one.id)).toHaveAttribute('aria-pressed', 'true');

  const edited = await exportFilm(page, scene, testInfo);
  for (const time of [1, 3.5, 6.5])
    expect(differenceIn(frameAt(plain, time), frameAt(edited, time))).toBeLessThan(SAME);
  expect(
    differenceIn(frameAt(plain, 5), frameAt(edited, 5), INSET),
    'the small picture is gone'
  ).toBeGreaterThan(20);
});

const cutTime = (page: Page): Promise<number> =>
  page.getByLabel('The cut', { exact: true }).evaluate((v) => (v as HTMLVideoElement).currentTime);

/** Play from a second of what is open until `past`, and check that the picture kept moving and nothing was refused. */
async function plays(page: Page, from: number, past: number): Promise<void> {
  await seek(page, from);
  await page.keyboard.press(' ');
  await expect.poll(() => cutTime(page), { timeout: 60_000 }).toBeGreaterThan(past);
  await page.keyboard.press('k');
  await expect(panel(page, 'Player').getByRole('alert')).toHaveCount(0);
}

test('it plays, from the clip before it to its end, and so does what is inside', async ({
  page,
  scene,
}) => {
  const one = await make(page, scene);
  await plays(page, 2, 7);
  await block(page, one.id).click();
  await toolButton(page, 'Open').click();
  await expect(bar(page)).toBeVisible();
  await plays(page, 0, 4);
  await bar(page).getByRole('button', { name: 'Back' }).click();
  // With something set on it, it is drawn first and then played as one picture.
  await scene.change([{ op: 'updateClip', clipId: one.id, patch: { opacity: 0.5 } }]);
  await expect.poll(async () => (await compoundClips(scene))[0]!.opacity).toBe(0.5);
  await openEditor(page, scene);
  await plays(page, 2, 7);
});

test('by keys and by double-click: make, open, rename, go back and take apart', async ({
  page,
  scene,
}) => {
  await choose(page, PARTS);
  await releaseFocus(page);
  await page.keyboard.press('Alt+g');
  await expect.poll(async () => (await compoundClips(scene)).length).toBe(1);
  await saved(page);
  const [one] = await compoundClips(scene);
  await page.keyboard.press('Alt+ArrowDown');
  await expect(bar(page)).toBeVisible();
  const name = bar(page).getByRole('textbox', { name: 'Name of the compound clip' });
  await name.fill('Harbour');
  await name.press('Enter');
  await expect.poll(async () => (await scene.timeline()).compounds![0]!.name).toBe('Harbour');
  await saved(page);
  await releaseFocus(page);
  await page.keyboard.press('Alt+ArrowUp');
  await expect(bar(page)).toHaveCount(0);
  await expect(block(page, one!.id)).toHaveAccessibleName(/^Harbour, compound clip/);

  await block(page, one!.id).dblclick();
  await expect(name).toHaveValue('Harbour');
  await bar(page).getByRole('button', { name: 'Whole video' }).click();
  await expect(bar(page)).toHaveCount(0);

  await block(page, one!.id).click({ button: 'right' });
  const menu = page.getByRole('menu', { name: 'Clip' });
  await expect(menu.getByRole('menuitem', { name: 'Take the compound clip apart' })).toBeVisible();
  await expect(menu).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Escape');

  await page.keyboard.press('Control+Shift+g');
  await expect.poll(async () => (await compoundClips(scene)).length).toBe(0);
});

test('opacity and a mask on it are drawn on the whole of it, and come off when it is taken apart', async ({
  page,
  scene,
}, testInfo) => {
  test.setTimeout(2 * RENDER_MS + 2 * 60_000);
  const one = await make(page, scene);
  const plain = await exportFilm(page, scene, testInfo);
  await openEditor(page, scene);
  await block(page, one.id).click();
  const inspector = await inspect(page);
  await setNumber(await openGroup(inspector, 'Opacity, blend and fades'), 'Opacity (%)', '50');
  await expect.poll(async () => (await compoundClips(scene))[0]!.opacity).toBe(0.5);
  await saved(page);
  const mask = await openGroup(inspector, 'Mask');
  await mask.getByRole('combobox', { name: 'Shape' }).selectOption('rect');
  await expect.poll(async () => (await compoundClips(scene))[0]!.mask?.shape).toBe('rect');
  await saved(page);

  const set = await exportFilm(page, scene, testInfo);
  expect(differenceIn(frameAt(plain, 2.5), frameAt(set, 2.5)), 'before it').toBeLessThan(SAME);
  for (const time of [3.5, 5, 7]) {
    const [was, is] = [frameAt(plain, time), frameAt(set, time)];
    const middle = { x: 0.3, y: 0.3, width: 0.4, height: 0.4 };
    const share = lightIn(is, middle) / lightIn(was, middle);
    expect(share, `half as bright inside the mask, at ${time} s`).toBeGreaterThan(0.4);
    expect(share, `half as bright inside the mask, at ${time} s`).toBeLessThan(0.6);
    expect(
      lightIn(is, { x: 0, y: 0, width: 0.2, height: 0.2 }),
      `nothing outside it, at ${time} s`
    ).toBeLessThan(6);
  }
  // The sound is not touched by what is done to the picture.
  expect(soundDifference(soundOf(plain), soundOf(set))).toBeLessThan(0.05);

  await openEditor(page, scene);
  await block(page, one.id).click();
  await toolButton(page, 'Take apart').click();
  await expect(notices(page)).toContainText(
    'What was set on the compound clip came off with it: mask, opacity.'
  );
  await expect.poll(async () => (await scene.timeline()).compounds ?? []).toEqual([]);
});

test('it plays at another speed and takes a transition from the clip before it', async ({
  page,
  scene,
}, testInfo) => {
  test.setTimeout(2 * RENDER_MS + 2 * 60_000);
  const one = await make(page, scene);
  const plain = await exportFilm(page, scene, testInfo);
  await openEditor(page, scene);
  await block(page, one.id).click();
  const speed = await openGroup(await inspect(page), 'Speed');
  await setNumber(speed, 'Speed (times)', '2');
  await expect.poll(async () => (await compoundClips(scene))[0]!.speed).toBe(2);
  await saved(page);
  const into = await inspect(page, 'Transition');
  await into.getByRole('combobox', { name: 'Into this clip' }).selectOption('dissolve');
  await expect
    .poll(async () => (await compoundClips(scene))[0]!.transitionIn?.type)
    .toBe('dissolve');
  await saved(page);

  const film = await exportFilm(page, scene, testInfo);
  expect(differenceIn(frameAt(plain, 1), frameAt(film, 1))).toBeLessThan(SAME);
  for (const time of [4, 4.5, 5.2])
    expect(
      differenceIn(frameAt(plain, 3 + (time - 3) * 2), frameAt(film, time)),
      `twice as fast, at ${time} s`
    ).toBeLessThan(6);
  const join = frameAt(film, 3);
  expect(differenceIn(join, frameAt(plain, 2.9)), 'not the clip before').toBeGreaterThan(SAME);
  expect(differenceIn(join, frameAt(plain, 3.05)), 'not the compound clip').toBeGreaterThan(SAME);
  const sound = soundOf(film);
  expect(sound.length / 8000).toBeCloseTo(5.5, 1);
  expect(levelOf(sound, 3.6, 5.4), 'its sound plays too').toBeGreaterThan(0.01);
});

test('an adjustment clip inside reaches under it until something is set on its picture', async ({
  page,
  scene,
}, testInfo) => {
  test.setTimeout(2 * RENDER_MS + 2 * 60_000);
  const look = {
    kind: 'adjustment',
    id: 'look',
    timelineIn: 4,
    timelineOut: 6,
    effects: [{ type: 'color', params: { saturation: 0 }, enabled: true }],
    opacity: 1,
    enabled: true,
  };
  const track = { id: 'track_look', kind: 'video', name: 'V3', clips: [look] };
  await scene.change([{ op: 'addTrack', track }]);
  await openEditor(page, scene);
  const one = await make(page, scene, ['inset', 'look']);
  const beside = { x: 0.55, y: 0.1, width: 0.4, height: 0.3 };
  const reaching = frameAt(await exportFilm(page, scene, testInfo), 5);
  expect(colourIn(reaching, INSET)).toBeLessThan(8);
  expect(colourIn(reaching, beside), 'the picture under it').toBeLessThan(8);

  await scene.change([{ op: 'updateClip', clipId: one.id, patch: { opacity: 0.99 } }]);
  const kept = frameAt(await exportFilm(page, scene, testInfo), 5);
  expect(colourIn(kept, INSET), 'what is inside').toBeLessThan(12);
  expect(colourIn(kept, beside), 'the picture under it').toBeGreaterThan(100);
});

test('two halves of one share the inside, and one can lie in another', async ({ page, scene }) => {
  const one = await make(page, scene);
  await seek(page, 5);
  await toolButton(page, 'Split').click();
  await expect.poll(async () => (await compoundClips(scene)).length).toBe(2);
  await saved(page);
  await block(page, one.id).dblclick();
  await expect(bar(page)).toContainText('Edits here change all 2 clips that play it.');
  await block(page, 'third').click();
  await toolButton(page, 'Delete').click();
  await expect(block(page, 'third')).toHaveCount(0);
  await saved(page);
  await bar(page).getByRole('button', { name: 'Back' }).click();
  expect((await compoundClips(scene)).map((c) => [c.timelineIn, c.sourceIn, c.sourceOut])).toEqual([
    [3, 0, 2],
    [5, 2, 5],
  ]);

  const halves = (await compoundClips(scene)).map((c) => c.id);
  const outer = await make(page, scene, ['first', ...halves]);
  await expect(block(page, outer.id)).toHaveAccessibleName(
    /^Compound clip 2, compound clip, 8\.00/
  );
  await block(page, outer.id).dblclick();
  await block(page, halves[0]!).dblclick();
  await expect(bar(page).getByRole('button', { name: 'Compound clip 2' })).toBeVisible();
  await expect(block(page, 'second')).toBeVisible();
  await bar(page).getByRole('button', { name: 'Compound clip 2' }).click();
  await expect(block(page, 'first')).toBeVisible();
  await expect(bar(page).getByRole('textbox')).toHaveValue('Compound clip 2');
  await bar(page).getByRole('button', { name: 'Whole video' }).click();
  await expect(block(page, outer.id)).toBeVisible();
});

test('what can not be made or taken apart is said', async ({ page, scene }) => {
  const refuses = async (sentence: string) => {
    await expect(notices(page).getByText(sentence)).toBeVisible();
    await saved(page);
  };
  await scene.change([
    {
      op: 'updateClip',
      clipId: 'third',
      patch: { transitionIn: { type: 'dissolve', duration: 0.5 } },
    },
  ]);
  await openEditor(page, scene);
  await choose(page, ['third', 'clicks']);
  await toolButton(page, 'Compound').click();
  await refuses('A transition joins a chosen clip to one left out');
  await scene.change([{ op: 'updateClip', clipId: 'third', patch: { transitionIn: null } }]);
  await openEditor(page, scene);

  await panel(page, 'Timeline').getByRole('button', { name: 'Solo A1', exact: true }).click();
  await saved(page);
  await choose(page, ['second', 'clicks']);
  await toolButton(page, 'Compound').click();
  await refuses('Turn solo off first');
  await panel(page, 'Timeline').getByRole('button', { name: 'Solo A1', exact: true }).click();
  await saved(page);
  expect((await scene.timeline()).compounds ?? []).toEqual([]);

  const one = await make(page, scene);
  await scene.change([{ op: 'updateClip', clipId: one.id, patch: { reverse: true } }]);
  await openEditor(page, scene);
  await block(page, one.id).click();
  await toolButton(page, 'Take apart').click();
  await refuses("It can't be taken apart while it plays backwards");
  expect(await compoundClips(scene)).toHaveLength(1);
  await expect(lane(page, 'V1')).toBeVisible();
});

test('the files for other editors hold the clips inside and name what is lost', async ({
  page,
  scene,
}, testInfo) => {
  const one = await make(page, scene);
  await scene.change([{ op: 'updateClip', clipId: one.id, patch: { opacity: 0.5 } }]);
  await page.goto(`${scene.path}/export`);
  const others = page.getByRole('region', { name: 'Other editors' });
  await expect(others.getByRole('listitem')).toContainText(
    'Compound clip “Compound clip”: written as the clips inside it, without its opacity'
  );
  const edl = readFileSync(
    await download(others.getByRole('link', { name: 'EDL' }), testInfo),
    'utf8'
  );
  expect(edl).toMatch(/Compound clip .*without its opacity/);
  expect(edl.match(/FROM CLIP NAME: bars\.mp4/g)?.length).toBeGreaterThanOrEqual(3);
  const otio = readFileSync(
    await download(others.getByRole('link', { name: 'OTIO' }), testInfo),
    'utf8'
  );
  expect(otio).not.toContain('compound_');
  expect(otio.match(/"OTIO_SCHEMA":\s*"Clip\.\d"/g)?.length).toBeGreaterThanOrEqual(5);
});
