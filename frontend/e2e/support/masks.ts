// A fake mask service for one test, speaking docs/design/13_mask_contract.md: what it "finds" is a made-up ellipse
// around the click, which moves right as the file plays, so a test knows where the mask must be in every frame. It
// listens in the test runner, which shares the app's network, and reads what it is sent with the runner's ffprobe.
import { execFile } from 'node:child_process';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { expect, type Page } from '@playwright/test';
import type {
  FollowedSubject,
  MaskAbilities,
  MaskedObject,
  MaskPrompt,
  MaskSubject,
  SeenObject,
  TimedPrompt,
} from '../../src/lib/api/generated/types.gen';

/** `hidden` loses the subject for the middle third of a follow; `cut_short` stops it halfway. */
export type MaskMode = 'normal' | 'busy' | 'cut_short' | 'hidden';

/** The ellipse's half axes, as parts of the picture's width and height. */
const RADIUS = { x: 0.12, y: 0.22 };
/** How far right it moves in a second of the file, as a part of the width. */
const SPEED = 0.08;
const RETRY_AFTER_S = 20;

const ABILITIES: MaskAbilities = {
  model: 'stand-in-ellipse',
  find: true,
  follow: true,
  prompts: ['points', 'box', 'text'],
  qualities: ['fast', 'better'],
  max_objects: 4,
  max_range_us: 60_000_000,
};

/** A sent file: the picture as displayed, and every frame's time from the file's start (none for a still). */
export interface Video {
  width: number;
  height: number;
  timesUs: number[];
}

interface FollowRequest {
  range: {
    start_us: number;
    end_us: number;
    direction: 'forward' | 'back' | 'both';
    quality: 'fast' | 'better';
  };
  subjects: FollowedSubject[];
}

/** What it was asked, for a test to check. */
export interface Asked {
  find: { subjects: MaskSubject[] }[];
  follow: FollowRequest[];
}

export interface MaskStandIn {
  server: Server;
  mode: MaskMode;
  asked: Asked;
}

interface Report {
  packets?: { pts_time?: string }[];
  streams?: { width: number; height: number; side_data_list?: { rotation?: number }[] }[];
  format?: { start_time?: string };
}

/** ffprobe's report as a `Video`. Packets come in decode order, so their times are sorted. */
export function videoOf(report: Report): Video {
  const stream = report.streams?.[0];
  if (!stream) throw new Error('the file has no picture');
  const turned = stream.side_data_list?.some((d) => Math.abs(d.rotation ?? 0) % 180 === 90);
  const start = Number(report.format?.start_time) || 0;
  const timesUs = (report.packets ?? [])
    .map((p) => Math.round((Number(p.pts_time) - start) * 1e6))
    .filter((time) => time >= 0)
    .sort((a, b) => a - b);
  return turned
    ? { width: stream.height, height: stream.width, timesUs }
    : { width: stream.width, height: stream.height, timesUs };
}

async function ffprobe(path: string): Promise<Video> {
  const entries = 'format=start_time:stream=width,height:stream_side_data=rotation:packet=pts_time';
  const { stdout } = await promisify(execFile)(
    'ffprobe',
    ['-v', 'error', '-select_streams', 'v:0', '-show_entries', entries, '-of', 'json', path],
    { maxBuffer: 16 * 1024 * 1024, timeout: 60_000 }
  );
  return videoOf(JSON.parse(stdout) as Report);
}

/** The point a prompt is about: its first click that keeps, else the middle of its box, else of the picture. */
function aim({ points, box, text }: MaskPrompt): { x: number; y: number } | null {
  const kept = points?.find((p) => p.keep);
  if (kept) return kept;
  if (box) return { x: (box.x1 + box.x2) / 2, y: (box.y1 + box.y2) / 2 };
  return text ? { x: 0.5, y: 0.5 } : null;
}

/**
 * Where a followed subject is at a time of the file: it was at the last prompt made at or before then (else the first)
 * and has moved right since.
 */
export function ellipseAt(prompts: TimedPrompt[], timeUs: number) {
  const aimed = prompts.flatMap(({ time_us, prompt }) => {
    const point = aim(prompt);
    return point ? [{ time_us, point }] : [];
  });
  const from = aimed.findLast((a) => a.time_us <= timeUs) ??
    aimed[0] ?? { time_us: prompts[0]!.time_us, point: { x: 0.5, y: 0.5 } };
  return {
    cx: from.point.x + (SPEED * (timeUs - from.time_us)) / 1e6,
    cy: from.point.y,
    rx: RADIUS.x,
    ry: RADIUS.y,
  };
}

/** The ellipse as a picture of this size holds it, or null when no pixel of it is in the picture. */
function seenAt(
  { cx, cy, rx, ry }: ReturnType<typeof ellipseAt>,
  width: number,
  height: number
): SeenObject | null {
  // The mask's pixels go down each column, the columns from the left: [from, to) of each stretch inside.
  const stretches: [number, number][] = [];
  let [left, right, top, bottom] = [width, 0, height, 0];
  for (let x = 0; x < width; x++) {
    const dx = ((x + 0.5) / width - cx) / rx;
    if (Math.abs(dx) > 1) continue;
    const half = ry * Math.sqrt(1 - dx * dx);
    const first = Math.max(0, Math.ceil((cy - half) * height - 0.5));
    const end = Math.min(height, Math.floor((cy + half) * height - 0.5) + 1);
    if (first >= end) continue;
    [left, right] = [Math.min(left, x), x + 1];
    [top, bottom] = [Math.min(top, first), Math.max(bottom, end)];
    const [from, to] = [x * height + first, x * height + end];
    const last = stretches.at(-1);
    // A column full to the bottom runs on into the next: no run of 0 between them.
    if (last?.[1] === from) last[1] = to;
    else stretches.push([from, to]);
  }
  if (!stretches.length) return null;
  const counts: number[] = [];
  let at = 0;
  for (const [from, to] of stretches) {
    counts.push(from - at, to - from);
    at = to;
  }
  if (at < width * height) counts.push(width * height - at);
  return {
    score: 0.97,
    box: { x1: left / width, y1: top / height, x2: right / width, y2: bottom / height },
    mask: { height, width, counts },
  };
}

class Refused extends Error {}

const must = (held: boolean, why: string): void => {
  if (!held) throw new Refused(why);
};

function checkSubjects(subjects: { object: number }[], prompts: MaskPrompt[]): void {
  must(subjects.length >= 1 && subjects.length <= 4, '1 to 4 subjects');
  must(new Set(subjects.map((s) => s.object)).size === subjects.length, 'a number each');
  must(
    subjects.every((s) => Number.isInteger(s.object) && s.object >= 1),
    'numbers from 1'
  );
  must(
    prompts.every((p) => aim(p) !== null || !!p.points?.length),
    'an empty prompt'
  );
}

function checkFollow({ range, subjects }: FollowRequest): void {
  const { start_us: start, end_us: end } = range;
  must(start < end && end - start <= ABILITIES.max_range_us, 'a range of at most 60 s');
  must(['forward', 'back', 'both'].includes(range.direction), 'a direction');
  checkSubjects(
    subjects,
    subjects.flatMap((s) => s.prompts.map((p) => p.prompt))
  );
  for (const { prompts } of subjects) {
    must(prompts.length >= 1 && prompts.length <= 64, '1 to 64 prompts');
    must(
      prompts.every(
        ({ time_us: t }, i) => t >= start && t < end && t > (prompts[i - 1]?.time_us ?? -1)
      ),
      'prompts inside the range, one a frame, earliest first'
    );
  }
}

/** The times to answer: those of the range, cut to one side of the prompts for `forward` and `back`. */
function framesOf({ range, subjects }: FollowRequest, { timesUs }: Video): number[] {
  const prompted = subjects.flatMap((s) => s.prompts.map((p) => p.time_us));
  /** The frame shown at a time: the last that starts at or before it. */
  const shown = (time: number) => timesUs.findLast((t) => t <= time) ?? 0;
  const from = range.direction === 'forward' ? shown(Math.min(...prompted)) : 0;
  const to = range.direction === 'back' ? shown(Math.max(...prompted)) : Infinity;
  return timesUs.filter((t) => t >= range.start_us && t < range.end_us && t >= from && t <= to);
}

/** The follow answer's lines. */
function followed(request: FollowRequest, video: Video, mode: MaskMode): object[] {
  const times = framesOf(request, video);
  const sent = mode === 'cut_short' ? Math.floor(times.length / 2) : times.length;
  const hidden = (i: number) =>
    mode === 'hidden' && i >= Math.floor(times.length / 3) && i < Math.ceil((times.length * 3) / 5);
  const frames = times.slice(0, sent).map((time_us, i) => ({
    type: 'frame',
    time_us,
    objects: request.subjects.map(({ object, prompts }): MaskedObject => ({
      object,
      seen: hidden(i) ? null : seenAt(ellipseAt(prompts, time_us), video.width, video.height),
    })),
  }));
  const cut_short =
    sent < times.length
      ? { at_us: times[sent], reason: 'The file could not be read further.' }
      : null;
  return [...frames, { type: 'done', frames: sent, cut_short }];
}

/** The two parts of a call, `request` first, read with the platform's own multipart parser. */
async function parts(incoming: IncomingMessage, second: 'frame' | 'file') {
  const chunks: Buffer[] = [];
  for await (const chunk of incoming) chunks.push(chunk as Buffer);
  const form = await new Response(Buffer.concat(chunks), {
    headers: { 'Content-Type': incoming.headers['content-type'] ?? '' },
  }).formData();
  must([...form.keys()].join() === `request,${second}`, `the parts request, then ${second}`);
  const request = JSON.parse(await new Response(form.get('request')).text()) as unknown;
  return { request, sent: await new Response(form.get(second)).arrayBuffer() };
}

async function probed(sent: ArrayBuffer, probe: (path: string) => Promise<Video>): Promise<Video> {
  const folder = await mkdtemp(join(tmpdir(), 'masks-'));
  try {
    const path = join(folder, 'sent');
    await writeFile(path, Buffer.from(sent));
    return await probe(path);
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

function reply(response: ServerResponse, status: number, body: object, headers = {}): void {
  response
    .writeHead(status, { 'Content-Type': 'application/json', ...headers })
    .end(JSON.stringify(body));
}

export function maskStandIn(probe: (path: string) => Promise<Video> = ffprobe): MaskStandIn {
  const asked: Asked = { find: [], follow: [] };

  async function answer(incoming: IncomingMessage, response: ServerResponse): Promise<void> {
    const route = `${incoming.method} ${incoming.url}`;
    if (route === 'GET /v1/masks') return reply(response, 200, ABILITIES);
    const finding = route === 'POST /v1/masks/find';
    if (!finding && route !== 'POST /v1/masks/follow')
      return reply(response, 404, { error: { code: 'bad_request', message: 'No such route.' } });
    // Read before answering, even to refuse: the sender is still sending.
    const { request, sent } = await parts(incoming, finding ? 'frame' : 'file');
    if (standIn.mode === 'busy') {
      const error = { code: 'busy', message: 'Another clip is being followed.' };
      const retry = { 'Retry-After': String(RETRY_AFTER_S) };
      return reply(response, 429, { error, retry_after_s: RETRY_AFTER_S }, retry);
    }
    if (finding) {
      const { subjects } = request as Asked['find'][number];
      checkSubjects(
        subjects,
        subjects.map((s) => s.prompt)
      );
      asked.find.push({ subjects });
      const { width, height } = await probed(sent, probe);
      const objects = subjects.map(({ object, prompt }): MaskedObject => {
        const ellipse = ellipseAt([{ time_us: 0, prompt }], 0);
        return { object, seen: seenAt(ellipse, width, height) };
      });
      return reply(response, 200, { objects });
    }
    const follow = request as FollowRequest;
    checkFollow(follow);
    asked.follow.push(follow);
    const lines = followed(follow, await probed(sent, probe), standIn.mode);
    response.writeHead(200, { 'Content-Type': 'application/x-ndjson' });
    for (const line of lines) response.write(`${JSON.stringify(line)}\n`);
    response.end();
  }

  const server = createServer((incoming, response) => {
    answer(incoming, response).catch((error: unknown) => {
      const [status, code] = error instanceof Refused ? [400, 'bad_request'] : [500, 'internal'];
      reply(response, status, { error: { code, message: String(error) } });
    });
  });
  const standIn: MaskStandIn = { server, mode: 'normal', asked };
  return standIn;
}

/** Point the stack's mask service at the stand-in while `run` goes, then clear it. */
export async function withMasks(
  page: Page,
  { server }: MaskStandIn,
  run: () => Promise<void>
): Promise<void> {
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  try {
    const data = { masks_url: `http://127.0.0.1:${port}` };
    await expect(await page.request.patch('/api/settings', { data })).toBeOK();
    await run();
  } finally {
    await page.goto('about:blank');
    const cleared = { masks_url: null };
    await expect(await page.request.patch('/api/settings', { data: cleared })).toBeOK();
    server.closeAllConnections();
    server.close();
  }
}
