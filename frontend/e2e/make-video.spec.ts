/**
 * "Make a video" on the projects page, against a fake OpenProcessor. The fake listens in the test runner, which
 * scripts/e2e.sh puts in the app container's network, so the app reaches it on 127.0.0.1.
 */
import { readFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Page } from '@playwright/test';
import { fixture, stack } from './support/env';
import { panel } from './support/editor';
import { Project } from './support/project';
import { expect, test } from './support/test';

const LIBRARY = '/curation/projects/family/library';

interface Fake {
  server: Server;
  /** Every request, as `METHOD /path`. */
  asked: string[];
}

function fakeOpenProcessor(): Fake {
  const picture = readFileSync(fixture('card.png'));
  const asked: string[] = [];
  const tile = (image_id: string, alt: string) => ({ image_id, media_kind: 'photo', alt });
  const json: Record<string, unknown> = {
    'GET /curation/projects': {
      projects: [{ slug: 'family', display_name: 'Family', kind: 'library', status: 'active' }],
      default_slug: 'family',
    },
    [`GET ${LIBRARY}/search/understand`]: {
      chips: [
        {
          chip_id: 'c1',
          kind: 'date',
          label: 'June 2026',
          typed: 'june',
          applied: true,
          filter: { taken_from: '2026-06-01' },
        },
      ],
      query: 'sea',
      filter: { taken_from: '2026-06-01' },
    },
    [`GET ${LIBRARY}/search`]: { photos: [tile('a1', 'Tram'), tile('b2', 'Waves')] },
    [`GET ${LIBRARY}/music`]: { tracks: [] },
    [`POST ${LIBRARY}/memories/from_prompt`]: { id: 'job1' },
    'GET /curation/projects/family/jobs/job1': {
      status: 'completed',
      result: { memory_id: 'mem1', title: 'The sea', photos: 12 },
      error_message: null,
    },
  };
  for (const id of ['a1', 'b2']) {
    json[`GET ${LIBRARY}/photos/${id}`] = {
      image_id: id,
      media_kind: 'photo',
      file_name: `${id}.png`,
      capture: { taken_local: '2026-06-10T10:00:00' },
    };
  }
  const server = createServer((request, response) => {
    const { pathname } = new URL(request.url ?? '/', 'http://fake');
    const route = `${request.method} ${pathname}`;
    asked.push(route);
    request.resume();
    if (/^GET \/curation\/projects\/family\/images\/\w+\/(thumbnail|file)$/.test(route)) {
      response.writeHead(200, { 'Content-Type': 'image/png' }).end(picture);
      return;
    }
    const found = json[route];
    response
      .writeHead(found ? 200 : 404, { 'Content-Type': 'application/json' })
      .end(JSON.stringify(found ?? { detail: 'no such route' }));
  });
  return { server, asked };
}

const CLEARED = {
  openprocessor_url: null,
  openprocessor_key: null,
  openprocessor_write_key: null,
};

async function connect(page: Page, fake: Fake, write: boolean): Promise<void> {
  await new Promise<void>((done) => fake.server.listen(0, '127.0.0.1', done));
  const { port } = fake.server.address() as AddressInfo;
  const data = {
    openprocessor_url: `http://127.0.0.1:${port}`,
    openprocessor_key: 'op_e2e_read',
    openprocessor_write_key: write ? 'op_e2e_write' : null,
  };
  await expect(await page.request.patch('/api/settings', { data })).toBeOK();
}

async function disconnect(page: Page, fake: Fake): Promise<void> {
  // A page still loading thumbnails would be answered with errors once the library is gone.
  await page.goto('about:blank');
  await expect(await page.request.patch('/api/settings', { data: CLEARED })).toBeOK();
  fake.server.closeAllConnections();
  fake.server.close();
}

const box = (page: Page) => page.getByRole('region', { name: 'Make a video', exact: true });

test(
  'without a library the box takes files and says what one would add',
  { tag: '@alone' },
  async ({ page }) => {
    await page.goto('/');
    const make = box(page);
    await expect(make.getByText('With a photo library (OpenProcessor)')).toBeVisible();
    await expect(
      make.getByRole('button', { name: 'Video, picture and sound files Choose files', exact: true })
    ).toBeAttached();
    await expect(make.getByRole('button', { name: 'Find picks', exact: true })).toHaveCount(0);
    await expect(
      make.getByRole('button', { name: 'Draft it in the library', exact: true })
    ).toHaveCount(0);
    await expect(make.getByRole('button', { name: 'Make the video', exact: true })).toBeDisabled();
  }
);

test(
  'a sentence becomes picks, one approval makes the project, and a reload keeps it',
  { tag: '@alone' },
  async ({ page }) => {
    const fake = fakeOpenProcessor();
    try {
      await connect(page, fake, true);
      await page.goto('/');
      const make = box(page);
      const words = `The sea in June ${Date.now().toString(36)}`;
      await make.getByLabel('What should the video be?', { exact: true }).fill(words);
      await make.getByRole('button', { name: 'Find picks', exact: true }).click();
      await expect(
        make.getByRole('button', { name: 'Remove June 2026', exact: true })
      ).toBeVisible();
      await expect(make.getByRole('list', { name: 'Picks' }).getByRole('listitem')).toHaveCount(2);
      await make.getByRole('button', { name: 'Remove pick 1: Tram', exact: true }).click();
      await expect(make.getByRole('list', { name: 'Picks' }).getByRole('listitem')).toHaveCount(1);
      expect(fake.asked.filter((r) => r.endsWith('/file'))).toEqual([]);

      await make.getByRole('button', { name: 'Draft it in the library', exact: true }).click();
      await expect(make.getByText('The library made the memory “The sea”')).toBeVisible();
      expect(fake.asked.filter((r) => r.startsWith('POST '))).toEqual([
        `POST ${LIBRARY}/memories/from_prompt`,
      ]);

      await make.getByRole('button', { name: 'Make the video', exact: true }).click();
      const progress = make.getByRole('list', { name: 'Progress' });
      await expect(
        progress.getByRole('listitem').filter({ hasText: 'Copy the picks' })
      ).toContainText('Done');
      expect(fake.asked.filter((r) => r.endsWith('/file'))).toEqual([
        'GET /curation/projects/family/images/b2/file',
      ]);
      // Without a model the project waits for one; with one the request is made, and withdrawn at once.
      if (stack.assistant) {
        await make.getByRole('button', { name: 'Cancel the request', exact: true }).click();
        await expect(make.getByText('The request was cancelled.')).toBeVisible();
      } else {
        await expect(make.getByRole('alert')).toContainText('No assistant is available.');
      }

      const open = make.getByRole('link', { name: 'Open the project', exact: true });
      const address = await open.getAttribute('href');
      await page.reload();
      await expect(open).toHaveAttribute('href', address!);
      expect(fake.asked.filter((r) => r.endsWith('/file'))).toHaveLength(1);

      await open.click();
      await page.waitForURL(/\/p\//);
      const project = Project.current(page, words);
      await project.waitForMedia(1);
      await panel(page, 'Media')
        .getByRole('button', { name: 'Send to the library', exact: true })
        .click();
      const send = page.getByRole('dialog', { name: 'Send to the library' });
      await expect(
        send.getByText('The files you tick are sent to the library Family')
      ).toBeVisible();
      await expect(send.getByRole('button', { name: 'Send 0 files', exact: true })).toBeDisabled();
      await send.getByRole('button', { name: 'Select all', exact: true }).click();
      await expect(send.getByRole('button', { name: 'Send 1 file', exact: true })).toBeEnabled();
      await send.getByRole('button', { name: 'Close', exact: true }).click();
      await project.remove();
    } finally {
      await disconnect(page, fake);
    }
  }
);

test(
  'without a write key nothing offers to write to the library',
  { tag: '@alone' },
  async ({ page }) => {
    const fake = fakeOpenProcessor();
    try {
      await connect(page, fake, false);
      await page.goto('/');
      const make = box(page);
      await make.getByLabel('What should the video be?', { exact: true }).fill('the sea');
      await make.getByRole('button', { name: 'Find picks', exact: true }).click();
      await expect(make.getByRole('list', { name: 'Picks' }).getByRole('listitem')).toHaveCount(2);
      await expect(
        make.getByRole('button', { name: 'Draft it in the library', exact: true })
      ).toHaveCount(0);
    } finally {
      await disconnect(page, fake);
    }
  }
);
