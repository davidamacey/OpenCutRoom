/**
 * The free sound search (Media panel, "Sounds") against a fake Hearth: search, add at the playhead, review, keep; the
 * same on a phone; and with the service off. No library is asked, and no preview is played: cutroom fetches those from
 * the libraries' own servers only, so the fake cannot stand in for one.
 */
import { createServer, type Server } from 'node:http';
import type { Locator, Page } from '@playwright/test';
import { openEditor, openReview, panel, seek } from './support/editor';
import { clicks, withHearth } from './support/hearth';
import { expect, test } from './support/test';

const SECONDS = 4;
const CREDIT = '"Rain on tin" by Ann, CC BY 4.0';

const item = (item_id: string, title: string, attribution: string) => ({
  source: 'openverse',
  item_id,
  title,
  creator: 'Ann',
  page_url: 'https://example.org/sound',
  // A library's address, so the player is there; `preload="none"` asks for nothing until it is played.
  preview_url: 'https://cdn.freesound.org/previews/e2e.mp3',
  seconds: SECONDS,
  bpm: null,
  licence: { id: 'CC-BY-4.0', url: 'https://example.org/licence', home_use_only: false },
  attribution,
});

const FOUND = item('rain1', 'Rain on tin', CREDIT);

/** `asked` gets every search the service was sent. `off` is its fetching being down. */
function fakeHearth({ off = false, asked = [] as string[] } = {}): Server {
  return createServer((request, response) => {
    const { pathname, searchParams } = new URL(request.url ?? '/', 'http://fake');
    request.resume();
    const json = (status: number, body: object) =>
      response.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(body));
    const route = `${request.method} ${pathname}`;
    if (route === 'GET /v1/sound/operations')
      json(200, {
        operations: [
          { id: 'library_import', ready: !off, reason: off ? 'its worker is not running' : null },
        ],
      });
    else if (route === 'GET /v1/sound/library/search') {
      asked.push(searchParams.get('q') ?? '');
      json(200, { items: [FOUND, item('wind1', 'Wind', '')], next_cursor: null });
    } else if (route === 'POST /v1/sound/jobs') json(202, { job_id: 'fetch1' });
    else if (route === 'GET /v1/sound/jobs/fetch1')
      json(200, {
        status: 'succeeded',
        progress: 1,
        outputs: [
          {
            id: 'out1',
            media_type: 'audio/wav',
            origin: FOUND,
            measured: { seconds: SECONDS, loudness_lufs: null },
          },
        ],
      });
    else if (route === 'GET /v1/sound/outputs/out1')
      response.writeHead(200, { 'Content-Type': 'audio/wav' }).end(clicks(SECONDS));
    else json(404, { detail: 'no such route' });
  });
}

async function openSounds(page: Page): Promise<Locator> {
  await panel(page, 'Media').getByRole('button', { name: 'Sounds', exact: true }).click();
  return page.getByRole('dialog', { name: 'Free music and sounds' });
}

async function searchRain(dialog: Locator): Promise<Locator> {
  await dialog.getByRole('radio', { name: 'Sound effects', exact: true }).click();
  await dialog.getByRole('searchbox', { name: 'Search words' }).fill('rain on a tent');
  await dialog.getByRole('button', { name: 'Search', exact: true }).click();
  const results = dialog.getByRole('list', { name: 'Results' });
  await expect(results.getByRole('listitem')).toHaveCount(2);
  return results.getByRole('listitem').filter({ hasText: 'Rain on tin' });
}

/** Nothing scrolls sideways: neither the page nor anything in the dialog. */
async function expectFits(dialog: Locator): Promise<void> {
  const overflow = await dialog.evaluate((root) =>
    [document.documentElement, root, ...root.querySelectorAll('*')]
      .filter((el) => {
        const { overflowX } = getComputedStyle(el);
        const scrolls = el === document.documentElement || /auto|scroll/.test(overflowX);
        return scrolls && el.scrollWidth > el.clientWidth;
      })
      .map((el) => `${el.tagName}.${el.className}`)
  );
  expect(overflow).toEqual([]);
  const box = (await dialog.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  for (const control of await dialog.locator('button, input, a, audio').all()) {
    const at = await control.boundingBox();
    if (at) expect(at.x + at.width).toBeLessThanOrEqual(box.x + box.width);
  }
}

test(
  'a free sound is found, added at the playhead, and reaches the cut only when kept',
  { tag: '@alone' },
  async ({ page, cut }) => {
    const asked: string[] = [];
    await withHearth(page, fakeHearth({ asked }), async () => {
      const effects = async () =>
        (await cut.timeline()).tracks.find((t) => t.name === 'Effects')?.clips ?? [];
      await openEditor(page, cut);
      await seek(page, 2);
      const dialog = await openSounds(page);
      await expect(dialog.getByText('Your search words leave the house')).toContainText(
        'Openverse'
      );
      expect(asked).toEqual([]);

      const found = await searchRain(dialog);
      expect(asked).toEqual(['rain on a tent']);
      await expect(found.getByRole('link', { name: 'CC-BY-4.0' })).toBeVisible();
      await expect(found.getByText(`Credit: ${CREDIT}`)).toBeVisible();
      const wind = dialog.getByRole('listitem').filter({ hasText: 'Wind' });
      await expect(wind).toContainText('Cannot be added.');
      await expect(wind.getByRole('button')).toHaveCount(0);

      await found.getByRole('button', { name: 'Add at 0:02.0' }).click();
      const added = dialog.getByRole('status').filter({ hasText: 'waits in Review' });
      await expect(added).toBeVisible({ timeout: 90_000 });
      await expect(added.getByText(CREDIT, { exact: true })).toBeVisible();
      expect(await effects()).toEqual([]);

      await added.getByRole('button', { name: 'Open Review' }).click();
      await expect(dialog).toBeHidden();
      await openReview(page);
      await panel(page, 'Review').getByRole('button', { name: 'Keep', exact: true }).click();
      await expect.poll(async () => (await effects()).length).toBe(1);
      expect((await effects())[0]).toMatchObject({ timelineIn: 2 });
      await expect(panel(page, 'Media').getByText('Rain on tin - Ann.wav')).toBeVisible();
      // The credit can still be read once the search is closed, from the file's details.
      await panel(page, 'Media')
        .getByRole('button', { name: 'Details of Rain on tin - Ann.wav' })
        .click();
      await expect(page.getByRole('dialog', { name: 'Rain on tin - Ann.wav' })).toContainText(
        CREDIT
      );
    });
  }
);

test('the sound search fits a phone', { tag: '@alone' }, async ({ page, project }) => {
  await withHearth(page, fakeHearth(), async () => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto(project.path);
    const dialog = await openSounds(page);
    await searchRain(dialog);
    await expectFits(dialog);
  });
});

test(
  'with the sound service off, the search says why',
  { tag: '@alone' },
  async ({ page, project }) => {
    const asked: string[] = [];
    await withHearth(page, fakeHearth({ off: true, asked }), async () => {
      await page.goto(project.path);
      const dialog = await openSounds(page);
      await expect(dialog.getByText('Free sounds are off')).toBeVisible();
      await expect(dialog).toContainText(
        'OpenSoundRoom cannot fetch free sounds now: its worker is not running.'
      );
      await expect(dialog.getByRole('searchbox')).toHaveCount(0);
      expect(asked).toEqual([]);
    });
  }
);
