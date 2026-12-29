/** The editing desk: level meters, changeable shortcuts, curves, Final Cut import, and the styles page. */
import type { Page } from '@playwright/test';
import { clipDuration } from '@scarlet/timeline';
import { clipBlock, openReview, panel, seek } from './support/editor';
import { expect, test } from './support/test';

/** Nothing on the page is wider than the window. */
const fits = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);

test('the meters are under the player and the finished mix can be measured', async ({
  page,
  cut,
}) => {
  void cut;
  const levels = page.getByRole('group', { name: 'Sound level' });
  await expect(levels.getByRole('meter')).toHaveCount(2);
  await levels.getByRole('button', { name: 'Measure loudness' }).click();
  await expect(levels.getByRole('status')).toContainText(/LUFS|No loudness to read/, {
    timeout: 60_000,
  });
});

test('a changed shortcut does its job, and Reset all puts the usual keys back', async ({
  page,
  cut,
}) => {
  await page.getByRole('button', { name: 'Keyboard shortcuts' }).click();
  const sheet = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
  await sheet.getByRole('button', { name: /^Change the key for Split/ }).click();
  await page.keyboard.press('j');
  // J already shuttles backwards, so it is refused.
  await expect(sheet.getByRole('alert')).toBeVisible();
  await sheet.getByRole('button', { name: /^Change the key for Split/ }).click();
  await page.keyboard.press('g');
  await expect(sheet.getByRole('button', { name: /^Reset the key for Split/ })).toBeVisible();
  await page.keyboard.press('Escape');

  await seek(page, 4);
  await page.keyboard.press('g');
  await expect.poll(async () => (await cut.clips('V1')).length).toBe(2);

  await page.getByRole('button', { name: 'Keyboard shortcuts' }).click();
  await sheet.getByRole('button', { name: 'Reset all' }).click();
  await expect(sheet.getByRole('button', { name: /^Reset the key for/ })).toHaveCount(0);
});

test('a position key takes a curve drawn by hand', async ({ page, cut }) => {
  await clipBlock(page, await cut.clip('V1')).click();
  await page.getByRole('tab', { name: 'Clip', exact: true }).click();
  const inspector = page.getByRole('region', { name: 'Inspector' });
  await inspector.getByRole('tab', { name: 'Picture', exact: true }).click();
  const addKey = inspector.getByRole('button', { name: 'Add a keyframe here' });
  await seek(page, 1);
  await addKey.click();
  await seek(page, 5);
  await addKey.click();

  await inspector
    .getByRole('combobox', { name: /^Curve after/ })
    .first()
    .selectOption('custom');
  await expect(inspector.getByRole('application', { name: /^Curve:/ })).toBeVisible();
  await expect
    .poll(async () => {
      const keys = (await cut.clip('V1')).keyframes ?? [];
      return keys.some((key) => Array.isArray(key.ease));
    })
    .toBe(true);
});

const FCPXML = `<?xml version="1.0" encoding="UTF-8"?>
<fcpxml version="1.10">
  <resources>
    <format id="r1" frameDuration="1/30s" width="640" height="360"/>
    <asset id="r2" name="bars" start="0s" duration="8s" hasVideo="1" hasAudio="1" format="r1">
      <media-rep kind="original-media" src="file:///footage/bars.mp4"/>
    </asset>
  </resources>
  <library>
    <event name="e2e">
      <project name="From Final Cut">
        <sequence format="r1" duration="3s">
          <spine>
            <asset-clip ref="r2" name="bars" offset="0s" start="2s" duration="3s"/>
          </spine>
        </sequence>
      </project>
    </event>
  </library>
</fcpxml>
`;

test('a Final Cut project comes in as a change to review', async ({ page, cut }) => {
  await panel(page, 'Media').getByRole('button', { name: 'Add', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Add media' });
  const chooser = page.waitForEvent('filechooser');
  await dialog.getByText('Import Final Cut XML').click();
  await (
    await chooser
  ).setFiles({
    name: 'cut.fcpxml',
    mimeType: 'application/xml',
    buffer: Buffer.from(FCPXML),
  });
  await expect(dialog).toBeHidden();

  // Nothing changes until the editor keeps it.
  expect(clipDuration(await cut.clip('V1'))).toBeGreaterThan(7);
  await openReview(page);
  await page
    .getByRole('region', { name: 'Review' })
    .getByRole('button', { name: 'Keep', exact: true })
    .first()
    .click();
  await expect.poll(async () => Math.round(clipDuration(await cut.clip('V1')))).toBe(3);
  expect(Math.round((await cut.clip('V1')).sourceIn)).toBe(2);
});

test(
  'the styles page is in the menu and fits a phone, as the editor does',
  { tag: '@alone' },
  async ({ page, cut }) => {
    await page.goto('/');
    await page.getByRole('link', { name: 'Styles' }).click();
    await expect(page.getByRole('heading', { name: 'Styles', level: 1 })).toBeVisible();

    await page.setViewportSize({ width: 390, height: 844 });
    expect(await fits(page)).toBe(true);
    await page.goto(cut.path);
    await expect(panel(page, 'Timeline')).toBeVisible();
    expect(await fits(page)).toBe(true);
  }
);

test('the Media panel shows all of its buttons', async ({ page, cut }) => {
  await page.goto(cut.path);
  const media = panel(page, 'Media');
  const edge = (await media.boundingBox())!;
  for (const name of ['Library', 'Sounds', 'Add']) {
    const box = (await media.getByRole('button', { name, exact: true }).boundingBox())!;
    expect(box.x + box.width, name).toBeLessThanOrEqual(edge.x + edge.width);
  }
});
