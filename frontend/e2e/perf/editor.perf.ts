// How smooth the editor is on a heavy project: each scenario's main-thread time, long tasks, frame times, input
// delay, requests and heap, printed as one table. Not part of the default e2e run; see playwright.perf.config.ts.
//   PERF_PROJECT=<id>  reuse a project made by an earlier run (and keep it)
//   PERF_KEEP=1        keep the project this run makes
//   PERF_OUT=<file>    also write the results as JSON
//   PERF_ONLY=<regex>  run only the scenarios it matches (opening the project always runs)
import { writeFileSync } from 'node:fs';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { buildHeavyProject, ensureLayout } from './heavyProject';
import { Meter } from './measure';

const API = '/engine/api';
const MEDIA_DIR = process.env.PERF_MEDIA_DIR ?? 'e2e/.artifacts/perf-media';

const timeline = (page: Page) => page.getByRole('region', { name: 'Timeline', exact: true });
const scroller = (page: Page) => timeline(page).locator('.overflow-x-auto').first();
const clips = (page: Page) => timeline(page).locator('button[data-clip]');

async function settled(page: Page): Promise<void> {
  await expect(page.locator('[aria-label="Timeline"][aria-busy="true"]')).toHaveCount(0, {
    timeout: 60_000,
  });
}

async function focusTimeline(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}

/** A drag with the mouse in `steps` moves, a frame apart. */
async function drag(
  page: Page,
  from: Locator,
  dx: number,
  steps = 30,
  edge?: 'tail'
): Promise<void> {
  const box = (await from.boundingBox())!;
  const x = edge ? box.x + box.width - 2 : box.x + Math.min(40, box.width / 2);
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= steps; i++) {
    await page.mouse.move(x + (dx * i) / steps, y);
    await page.evaluate(() => new Promise(requestAnimationFrame));
  }
  await page.mouse.up();
}

/** Blade at ten points of the first clips, each a saved edit. */
async function bladeTen(page: Page): Promise<void> {
  const ruler = timeline(page).getByRole('slider', { name: 'Playhead' });
  const box = (await ruler.boundingBox())!;
  for (let i = 0; i < 10; i++) {
    await page.mouse.click(box.x + 50 + i * 37, box.y + box.height / 2);
    await focusTimeline(page);
    await page.keyboard.press('c');
  }
  await settled(page);
}

/** Lay the cut out again after a scenario's edit, and wait until the editor shows it. */
async function restore(page: Page, projectId: string): Promise<void> {
  await settled(page);
  if (await ensureLayout(page.request, projectId)) {
    await page.waitForResponse((r) => r.url().includes('view=workspace'), { timeout: 30_000 });
    await settled(page);
  }
  await page.keyboard.press('Escape');
}

test('editor perf on a heavy project', async ({ page }) => {
  test.setTimeout(40 * 60_000);
  const password = process.env.E2E_PASSWORD;
  if (!password) throw new Error('E2E_PASSWORD is not set');
  await page.goto('/login');
  await page.getByLabel('Password').fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.waitForURL((url) => url.pathname === '/');

  const reused = process.env.PERF_PROJECT;
  const projectId =
    reused ?? (await buildHeavyProject(page.request, `Perf ${Date.now().toString(36)}`, MEDIA_DIR));
  console.log(`perf project ${projectId}`);
  await ensureLayout(page.request, projectId);

  const meter = await Meter.attach(page);
  try {
    await meter.measure(
      'open to interactive timeline',
      async () => {
        await page.goto(`/p/${projectId}`);
        await expect(clips(page).first()).toBeVisible({ timeout: 60_000 });
        await settled(page);
      },
      true
    );
    // Pictures, peaks and the stream settle before the interactions.
    await page.waitForLoadState('networkidle', { timeout: 60_000 }).catch(() => undefined);
    console.log(`clip blocks drawn: ${await clips(page).count()}`);

    await meter.measure('zoom in and out (+/- x8 each)', async () => {
      await focusTimeline(page);
      for (let i = 0; i < 8; i++) await page.keyboard.press('+');
      for (let i = 0; i < 8; i++) await page.keyboard.press('-');
    });

    await meter.measure('scroll timeline (60 wheel steps)', async () => {
      const box = (await scroller(page).boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + 60);
      for (let i = 0; i < 60; i++) {
        await page.mouse.wheel(120, 0);
        await page.evaluate(() => new Promise(requestAnimationFrame));
      }
    });
    await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('[aria-label="Timeline"] .overflow-x-auto');
      if (el) el.scrollLeft = 0;
    });

    await meter.measure('scrub playhead on ruler (60 moves)', async () => {
      const ruler = timeline(page).getByRole('slider', { name: 'Playhead' });
      const box = (await ruler.boundingBox())!;
      await page.mouse.move(box.x + 20, box.y + box.height / 2);
      await page.mouse.down();
      for (let i = 1; i <= 60; i++) {
        await page.mouse.move(box.x + 20 + i * 12, box.y + box.height / 2);
        await page.evaluate(() => new Promise(requestAnimationFrame));
      }
      await page.mouse.up();
    });

    // Skimming (S) is off by default: on for this scenario only.
    await focusTimeline(page);
    await page.keyboard.press('s');
    await meter.measure('skim over the timeline (60 moves)', async () => {
      const box = (await scroller(page).boundingBox())!;
      for (let i = 1; i <= 60; i++) {
        await page.mouse.move(box.x + i * 12, box.y + 80);
        await page.evaluate(() => new Promise(requestAnimationFrame));
      }
    });
    await focusTimeline(page);
    await page.keyboard.press('s');

    await meter.measure('drag a clip (30 moves) and save', async () => {
      await drag(page, clips(page).nth(3), 150);
      await settled(page);
    });
    await restore(page, projectId);

    await meter.measure('trim a clip edge (30 moves) and save', async () => {
      await drag(page, clips(page).nth(6), -40, 30, 'tail');
      await settled(page);
    });
    await restore(page, projectId);

    await meter.measure('blade at the playhead x10', () => bladeTen(page));
    await restore(page, projectId);

    if (!process.env.PERF_ONLY || /undo/i.test(process.env.PERF_ONLY)) {
      await bladeTen(page);
      await meter.measure('undo x10', async () => {
        await focusTimeline(page);
        for (let i = 0; i < 10; i++) await page.keyboard.press('Control+z');
        await settled(page);
      });
      await restore(page, projectId);
    }

    await meter.measure('select 30 clips and move them', async () => {
      const count = Math.min(30, await clips(page).count());
      for (let i = 0; i < count; i += 1) {
        await clips(page)
          .nth(i)
          .click({ modifiers: ['Shift'], force: true });
      }
      await drag(page, clips(page).nth(0), 80);
      await settled(page);
    });
    await restore(page, projectId);

    await meter.measure('type in the inspector', async () => {
      await page.keyboard.press('Escape');
      await clips(page).nth(2).click();
      await page.getByRole('tab', { name: 'Clip' }).click();
      const field = page.locator('#side-panel input[type="number"]:not([disabled])').first();
      await field.click();
      await field.fill('');
      await page.keyboard.type('0.75', { delay: 30 });
      await page.keyboard.press('Tab');
      await settled(page);
    });
    await restore(page, projectId);

    await meter.measure('open and close panels (tabs, shortcuts) x5', async () => {
      for (let i = 0; i < 5; i++) {
        for (const name of ['Assistant', 'Transcript', 'Quick edits', 'Clip']) {
          await page.getByRole('tab', { name }).click();
        }
        await focusTimeline(page);
        await page.keyboard.press('?');
        await page.keyboard.press('Escape');
      }
    });

    await meter.measure('J/K/L shuttle (L 3s, K)', async () => {
      await focusTimeline(page);
      await page.keyboard.press('Home');
      await page.keyboard.press('l');
      await page.waitForTimeout(3000);
      await page.keyboard.press('k');
    });

    await meter.measure('media bin: scroll 200 items', async () => {
      const bin = page.getByRole('region', { name: 'Media', exact: true });
      const box = (await bin.boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + 200);
      for (let i = 0; i < 40; i++) {
        await page.mouse.wheel(0, 300);
        await page.evaluate(() => new Promise(requestAnimationFrame));
      }
    });

    await meter.measure('waveforms: zoom in on audio and scroll', async () => {
      await focusTimeline(page);
      for (let i = 0; i < 4; i++) await page.keyboard.press('+');
      const box = (await scroller(page).boundingBox())!;
      await page.mouse.move(box.x + box.width / 2, box.y + 60);
      for (let i = 0; i < 30; i++) {
        await page.mouse.wheel(200, 0);
        await page.evaluate(() => new Promise(requestAnimationFrame));
      }
      await page.waitForLoadState('networkidle', { timeout: 30_000 }).catch(() => undefined);
    });
    console.log(
      `waveform canvases: ${await timeline(page).locator('canvas').count()}, filmstrip images: ${await timeline(page).locator('img').count()}`
    );
  } finally {
    console.log(`\n${meter.table()}\n`);
    if (process.env.PERF_OUT)
      writeFileSync(process.env.PERF_OUT, JSON.stringify(meter.results, null, 2));
    if (!reused && process.env.PERF_KEEP !== '1') {
      await page.goto('about:blank');
      await page.request.delete(`${API}/projects/${projectId}`);
    }
  }
});
