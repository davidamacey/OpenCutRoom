/**
 * The Sound tab against a fake Hearth with a sound model: ask, wait, listen, add, review, keep; and the same page with
 * the sound service off. The fake listens in the test runner, which shares the app's network.
 */
import { createServer, type Server } from 'node:http';
import type { Page } from '@playwright/test';
import { openEditor, openReview, panel } from './support/editor';
import { clicks, withHearth } from './support/hearth';
import { expect, test } from './support/test';

const SECONDS = 8;

const LICENCE = { id: 'Fake-1.0', url: 'https://example.org/licence', home_use_only: true };

/** `off` is the sound service being down behind a gateway that still answers. */
function fakeHearth(off: boolean): Server {
  const model = {
    id: 'fake-music',
    name: 'Fake music',
    kind: 'sound',
    capabilities: ['music'],
    state: off ? 'error' : 'ready',
    available: true,
    reason: off ? 'its status feed is not reachable' : null,
    licence_info: LICENCE,
    limits: { min_seconds: 1, max_seconds: 60, max_count: 1, accepts: [] },
  };
  const output = {
    id: 'out1',
    media_type: 'audio/wav',
    origin: { revision: 'r1', licence: LICENCE, seed: 1 },
    measured: { seconds: SECONDS, loudness_lufs: -14 },
  };
  let reads = 0;
  return createServer((request, response) => {
    const { pathname } = new URL(request.url ?? '/', 'http://fake');
    request.resume();
    const json = (status: number, body: object) =>
      response.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(body));
    const route = `${request.method} ${pathname}`;
    if (route === 'GET /v1/hearth/status') json(200, { models: [model] });
    else if (route === 'POST /v1/sound/jobs') json(202, { job_id: 'job1' });
    else if (route === 'GET /v1/sound/jobs/job1')
      json(
        200,
        ++reads < 2
          ? { status: 'running', progress: 0.5, summary: 'Composing' }
          : { status: 'succeeded', progress: 1, outputs: [output] }
      );
    else if (route === 'GET /v1/sound/outputs/out1')
      response.writeHead(200, { 'Content-Type': 'audio/wav' }).end(clicks(SECONDS));
    else json(404, { detail: 'no such route' });
  });
}

async function soundTab(page: Page, path: string): Promise<void> {
  await page.goto(`${path}/generate`);
  await page.getByRole('radio', { name: 'Sound', exact: true }).click();
}

test(
  'a sound is asked for, heard, added, reviewed and kept',
  { tag: '@alone' },
  async ({ page, cut }) => {
    await withHearth(page, fakeHearth(false), async () => {
      await soundTab(page, cut.path);
      await expect(page.getByText('home use only').first()).toBeVisible();
      await expect(page.getByLabel('Length (seconds)')).not.toHaveValue('30');
      await page.getByLabel('Prompt').fill('a steady click');
      await page.getByRole('button', { name: 'Generate', exact: true }).click();

      const queue = page.getByRole('region', { name: 'Queue' });
      const player = queue.locator('audio');
      await expect(player).toBeVisible({ timeout: 90_000 });
      // Loaded once: loading again on every look would never let it get anywhere.
      await player.evaluate((a: HTMLAudioElement) => a.load());
      await expect
        .poll(() => player.evaluate((a: HTMLAudioElement) => a.readyState))
        .toBeGreaterThan(0);
      await queue.getByRole('button', { name: 'Add to the cut' }).click();
      await expect(queue.getByText('Waits in Review')).toBeVisible();

      await openEditor(page, cut);
      await openReview(page);
      await panel(page, 'Review').getByRole('button', { name: 'Keep', exact: true }).click();
      await expect
        .poll(
          async () => (await cut.timeline()).tracks.find((t) => t.name === 'Music')?.clips.length
        )
        .toBe(1);
    });
  }
);

test(
  'with the sound service off, the page says why and pictures stay',
  { tag: '@alone' },
  async ({ page, project }) => {
    await withHearth(page, fakeHearth(true), async () => {
      await soundTab(page, project.path);
      await expect(page.getByText('Fake music: its status feed is not reachable')).toBeVisible();
      await expect(page.getByRole('button', { name: 'Generate', exact: true })).toBeDisabled();
      await expect(page.getByRole('radio', { name: 'Picture', exact: true })).toBeEnabled();
    });
  }
);
