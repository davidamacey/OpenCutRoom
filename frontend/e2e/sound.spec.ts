/**
 * The Sound tab against a fake Hearth with a sound model: ask, wait, listen, add, review, keep; and the same page with
 * the sound service off. The fake listens in the test runner, which shares the app's network.
 */
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Page } from '@playwright/test';
import { openEditor, openReview, panel } from './support/editor';
import { expect, test } from './support/test';

const SECONDS = 8;
const RATE = 8000;

/** A click every half second, as a 16-bit mono WAV. */
function clicks(): Buffer {
  const samples = SECONDS * RATE;
  const wav = Buffer.alloc(44 + samples * 2);
  wav.write('RIFF', 0);
  wav.writeUInt32LE(36 + samples * 2, 4);
  wav.write('WAVEfmt ', 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(RATE, 24);
  wav.writeUInt32LE(RATE * 2, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write('data', 36);
  wav.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++)
    if (i % (RATE / 2) < 80) wav.writeInt16LE(i % 8 < 4 ? 20_000 : -20_000, 44 + i * 2);
  return wav;
}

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
      response.writeHead(200, { 'Content-Type': 'audio/wav' }).end(clicks());
    else json(404, { detail: 'no such route' });
  });
}

async function withHearth(page: Page, off: boolean, run: () => Promise<void>): Promise<void> {
  const server = fakeHearth(off);
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  const data = { hearth_url: `http://127.0.0.1:${port}`, hearth_key: 'e2e' };
  try {
    await expect(await page.request.patch('/api/settings', { data })).toBeOK();
    await run();
  } finally {
    await page.goto('about:blank');
    const cleared = { hearth_url: null, hearth_key: null };
    await expect(await page.request.patch('/api/settings', { data: cleared })).toBeOK();
    server.closeAllConnections();
    server.close();
  }
}

async function soundTab(page: Page, path: string): Promise<void> {
  await page.goto(`${path}/generate`);
  await page.getByRole('radio', { name: 'Sound', exact: true }).click();
}

test('a sound is asked for, heard, added, reviewed and kept', async ({ page, cut }) => {
  await withHearth(page, false, async () => {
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
      .poll(async () => (await cut.timeline()).tracks.find((t) => t.name === 'Music')?.clips.length)
      .toBe(1);
  });
});

test('with the sound service off, the page says why and pictures stay', async ({
  page,
  project,
}) => {
  await withHearth(page, true, async () => {
    await soundTab(page, project.path);
    await expect(page.getByText('Fake music: its status feed is not reachable')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Generate', exact: true })).toBeDisabled();
    await expect(page.getByRole('radio', { name: 'Picture', exact: true })).toBeEnabled();
  });
});
