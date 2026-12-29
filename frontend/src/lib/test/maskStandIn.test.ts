/**
 * The browser tests' stand-in for the mask service (e2e/support/masks.ts), against docs/design/13_mask_contract.md and
 * the contract's example files. A fake probe says what the sent file holds, so no FFmpeg is needed.
 */
import { readFileSync } from 'node:fs';
import type { AddressInfo } from 'node:net';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { ellipseAt, maskStandIn, videoOf, type Video } from '../../../e2e/support/masks';
import type { Mask, MaskedObject, MaskFrame } from '#lib/api/generated/types.gen.js';

const example = (name: string): string =>
  readFileSync(
    new URL(`../../../../crates/cutroom-suite/tests/fixtures/masks/${name}`, import.meta.url),
    'utf8'
  );

/** Ten frames, a tenth of a second apart, of a 64 by 36 picture. */
const VIDEO: Video = {
  width: 64,
  height: 36,
  timesUs: Array.from({ length: 10 }, (_, i) => i * 100_000),
};

const stand = maskStandIn(async () => VIDEO);
let base = '';

beforeAll(async () => {
  await new Promise<void>((done) => stand.server.listen(0, '127.0.0.1', done));
  base = `http://127.0.0.1:${(stand.server.address() as AddressInfo).port}`;
});
afterAll(() => {
  stand.server.closeAllConnections();
  stand.server.close();
});
beforeEach(() => {
  stand.mode = 'normal';
  stand.asked.find.length = 0;
  stand.asked.follow.length = 0;
});

function send(path: string, parts: [string, string | Blob][]): Promise<Response> {
  const body = new FormData();
  for (const [name, value] of parts) body.append(name, value);
  return fetch(`${base}${path}`, { method: 'POST', body });
}

const click = (x: number, y: number) => ({ points: [{ x, y, keep: true }] });

const find = (subjects: unknown) =>
  send('/v1/masks/find', [
    ['request', JSON.stringify({ subjects })],
    ['frame', new Blob(['png'])],
  ]);

interface Line {
  type: 'frame' | 'done';
  time_us: number;
  objects: MaskedObject[];
  frames: number;
  cut_short: { at_us: number; reason: string } | null;
}

interface Ask {
  start_us?: number;
  end_us?: number;
  direction?: string;
  times?: number[];
  at?: [number, number];
}

const followRequest = ({
  start_us = 0,
  end_us = 1_000_000,
  direction = 'both',
  times = [0],
  at = [0.25, 0.5],
}: Ask) => ({
  range: { start_us, end_us, direction, quality: 'better' },
  subjects: [{ object: 1, prompts: times.map((time_us) => ({ time_us, prompt: click(...at) })) }],
});

const follow = (ask: Ask = {}) =>
  send('/v1/masks/follow', [
    ['request', JSON.stringify(followRequest(ask))],
    ['file', new Blob(['mp4'])],
  ]);

async function lines(ask: Ask = {}): Promise<Line[]> {
  const response = await follow(ask);
  expect(response.status).toBe(200);
  expect(response.headers.get('content-type')).toBe('application/x-ndjson');
  return (await response.text())
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line) as Line);
}

/** Whether the pixel at (x, y), 0 to 1, is in the mask: runs go down each column, outside first. */
function inside(mask: Mask, x: number, y: number): boolean {
  let left = Math.floor(x * mask.width) * mask.height + Math.floor(y * mask.height);
  let on = false;
  for (const run of mask.counts) {
    if (left < run) return on;
    left -= run;
    on = !on;
  }
  throw new Error('the pixel is past the runs');
}

/** The rules of a mask in the contract. */
function checkRuns(mask: Mask): void {
  expect([mask.width, mask.height]).toEqual([VIDEO.width, VIDEO.height]);
  expect(mask.counts.reduce((sum, run) => sum + run, 0)).toBe(mask.width * mask.height);
  expect(mask.counts.slice(1)).not.toContain(0);
}

const keys = (value: unknown): string[] => Object.keys(value as object).sort();

describe('abilities', () => {
  it('has the fields of the example', async () => {
    const answer = await (await fetch(`${base}/v1/masks`)).json();
    expect(keys(answer)).toEqual(keys(JSON.parse(example('abilities.json'))));
    expect(answer).toMatchObject({ find: true, follow: true, max_objects: 4 });
  });

  it('knows no other route', async () => {
    expect((await fetch(`${base}/v1/other`)).status).toBe(404);
  });
});

describe('find', () => {
  it('answers every subject in order, with a mask under its click', async () => {
    const response = await find([
      { object: 2, prompt: click(0.75, 0.5) },
      { object: 1, prompt: click(0.25, 0.5) },
    ]);
    expect(response.status).toBe(200);
    const { objects } = (await response.json()) as { objects: MaskedObject[] };
    expect(objects.map((o) => o.object)).toEqual([2, 1]);
    const [right, left] = objects.map((o) => o.seen!);
    checkRuns(left!.mask);
    checkRuns(right!.mask);
    expect(inside(left!.mask, 0.25, 0.5)).toBe(true);
    expect(inside(left!.mask, 0.75, 0.5)).toBe(false);
    expect(inside(right!.mask, 0.75, 0.5)).toBe(true);
    expect(inside(left!.mask, 0, 0)).toBe(false);
    // An ellipse, not its box: the corner of the box is outside.
    expect(inside(left!.mask, left!.box.x1, left!.box.y1)).toBe(false);
    expect(left!.box.x1).toBeCloseTo(0.25 - 0.12, 1);
    expect(left!.box.x2).toBeCloseTo(0.25 + 0.12, 1);
    expect(left!.box.y1).toBeCloseTo(0.5 - 0.22, 1);
    expect(left!.box.y2).toBeCloseTo(0.5 + 0.22, 1);
    expect(stand.asked.find).toHaveLength(1);
  });

  it('keeps the runs valid when the subject crosses the edges', async () => {
    const response = await find([{ object: 1, prompt: click(0, 0) }]);
    const { objects } = (await response.json()) as { objects: MaskedObject[] };
    checkRuns(objects[0]!.seen!.mask);
    expect(objects[0]!.seen!.mask.counts[0]).toBe(0);
  });

  it('refuses parts out of order, and a subject without a prompt', async () => {
    const swapped = await send('/v1/masks/find', [
      ['frame', new Blob(['png'])],
      ['request', JSON.stringify({ subjects: [{ object: 1, prompt: click(0.5, 0.5) }] })],
    ]);
    expect(swapped.status).toBe(400);
    expect(await swapped.json()).toMatchObject({ error: { code: 'bad_request' } });
    expect((await find([{ object: 1, prompt: {} }])).status).toBe(400);
  });
});

describe('follow', () => {
  it('answers every frame of the range in order, then done', async () => {
    const answer = await lines({ start_us: 200_000, end_us: 600_000, times: [200_000] });
    const done = answer.pop()!;
    expect(done).toEqual({ type: 'done', frames: 4, cut_short: null });
    expect(answer.map((l) => l.time_us)).toEqual([200_000, 300_000, 400_000, 500_000]);
    const written = JSON.parse(example('follow_answer.ndjson').split('\n')[0]!) as MaskFrame;
    expect(keys(answer[0])).toEqual(keys(written));
    expect(keys(answer[0]!.objects[0]!.seen)).toEqual(keys(written.objects[0]!.seen));
    for (const line of answer) checkRuns(line.objects[0]!.seen!.mask);
  });

  it('moves the ellipse right from the prompted frame, as ellipseAt says', async () => {
    const answer = (await lines()).slice(0, -1);
    const prompts = followRequest({}).subjects[0]!.prompts;
    expect(ellipseAt(prompts, 0).cx).toBeCloseTo(0.25);
    expect(ellipseAt(prompts, 900_000).cx).toBeCloseTo(0.25 + 0.08 * 0.9);
    for (const line of [answer[0]!, answer[9]!]) {
      const { seen } = line.objects[0]!;
      const { cx } = ellipseAt(prompts, line.time_us);
      expect((seen!.box.x1 + seen!.box.x2) / 2).toBeCloseTo(cx, 1);
    }
    expect(answer[9]!.objects[0]!.seen!.box.x1).toBeGreaterThan(
      answer[0]!.objects[0]!.seen!.box.x1
    );
  });

  it('follows forward from the frame shown at the prompt, and back up to it', async () => {
    const ask = { times: [450_000] };
    const forward = await lines({ ...ask, direction: 'forward' });
    expect(forward[0]!.time_us).toBe(400_000);
    expect(forward.at(-1)!.frames).toBe(6);
    const back = await lines({ ...ask, direction: 'back' });
    expect(back.at(-2)!.time_us).toBe(400_000);
    expect(back.at(-1)!.frames).toBe(5);
  });

  it('hides the subject for the middle frames, under the same number', async () => {
    stand.mode = 'hidden';
    const answer = (await lines()).slice(0, -1);
    const hidden = answer.map((l) => l.objects[0]!.seen === null);
    expect(hidden).toEqual([false, false, false, true, true, true, false, false, false, false]);
    expect(answer.map((l) => l.objects[0]!.object)).toEqual(Array(10).fill(1));
  });

  it('can stop early, naming the first missing frame', async () => {
    stand.mode = 'cut_short';
    const answer = await lines();
    const done = answer.pop()!;
    expect(answer).toHaveLength(5);
    expect(done).toMatchObject({ frames: 5, cut_short: { at_us: 500_000 } });
    expect(done.cut_short!.reason).toMatch(/\.$/);
  });

  it('can be busy, saying when to try again', async () => {
    stand.mode = 'busy';
    for (const response of [await follow(), await find([{ object: 1, prompt: click(0.5, 0.5) }])]) {
      expect(response.status).toBe(429);
      expect(response.headers.get('retry-after')).toBe('20');
      const answer = await response.json();
      expect(keys(answer)).toEqual(keys(JSON.parse(example('busy.json'))));
      expect(answer).toMatchObject({ error: { code: 'busy' }, retry_after_s: 20 });
    }
    expect((await fetch(`${base}/v1/masks`)).status).toBe(200);
  });

  it('refuses a prompt outside the range, and a range over 60 seconds', async () => {
    expect((await follow({ times: [2_000_000] })).status).toBe(400);
    expect((await follow({ end_us: 61_000_000 })).status).toBe(400);
  });
});

describe('videoOf', () => {
  it('takes the start time off, sorts decode order, and turns a rotated picture', () => {
    const report = {
      packets: [{ pts_time: '1.400000' }, { pts_time: '1.500000' }, { pts_time: '1.433333' }],
      streams: [{ width: 1920, height: 1080, side_data_list: [{ rotation: -90 }] }],
      format: { start_time: '1.400000' },
    };
    expect(videoOf(report)).toEqual({ width: 1080, height: 1920, timesUs: [0, 33_333, 100_000] });
  });

  it('reads a still picture, which has no times', () => {
    expect(videoOf({ streams: [{ width: 640, height: 360 }] })).toEqual({
      width: 640,
      height: 360,
      timesUs: [],
    });
  });
});
