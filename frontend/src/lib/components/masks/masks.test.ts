// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { MediaAsset, type MediaClip } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { FindMask, FollowMask } from '#lib/api/generated/types.gen.js';
import { EditorSession } from '#lib/editor/session.svelte.js';
import { Inspector } from '#lib/inspector/inspector.svelte.js';
import { mediaClip } from '#lib/inspector/targets.js';
import { maskWork } from '#lib/masks/work.svelte.js';
import { failure, fakeServer, job, type Answer } from '#lib/test/fakeServer.js';
import { mountUi } from '#lib/test/mountUi.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { asset, media, timeline, track } from '#lib/timeline/testFixtures.js';
import SubjectMask from '../inspector/SubjectMask.svelte';
import MaskOverlay from './MaskOverlay.svelte';

const held = vi.hoisted(() => ({
  session: null as unknown,
  timeline: null as unknown,
  engine: {
    proposeChangeSummary: vi.fn(),
    frameUrl: (id: string, t: number) => `/frame/${id}?t=${t.toFixed(3)}`,
  },
}));
vi.mock('#lib/editor/session.svelte.js', async (original) => ({
  ...(await original<object>()),
  editorSession: () => held.session,
}));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => held.timeline }));
vi.mock('#lib/engine/client.js', () => ({
  engine: held.engine,
  engineError: (e: Error) => e.message,
}));

const FIXTURES = join(
  import.meta.dirname,
  '../../../../../crates/cutroom-suite/tests/fixtures/masks'
);
const contract = (name: string) =>
  JSON.parse(readFileSync(join(FIXTURES, `${name}.json`), 'utf-8'));
const abilities = contract('abilities');
const ready = { ready: true, reason: null, abilities };
const seen = { time_us: 11_000_000, objects: [contract('find_answer').objects[0]] };
const FIND = 'POST /api/projects/p1/masks/find';
const FOLLOW = 'POST /api/projects/p1/masks/follow';

const worn = {
  mediaId: 'mask',
  sourceStart: 10,
  use: 'cutout',
  invert: false,
  feather: 0,
  grow: 0,
};

/**
 * The editor of a phone-shaped cut, the playhead on second 11 of the file: the wide picture lies in the middle of the
 * canvas, 607.5 high from 656.25 down.
 */
async function open(routes: Record<string, Answer>, clip: Partial<MediaClip> = {}) {
  const server = fakeServer({ 'GET /api/masks': ready, ...routes });
  const session = new EditorSession('p1');
  const file = (id: string, duration: number) =>
    MediaAsset.parse({ ...asset(id, duration), width: 1920, height: 1080 });
  session.project = {
    id: 'p1',
    head: 'v1',
    branch: 'main',
    settings: { fps: 30, width: 1080, height: 1920 },
    media: [file('m1', 100), file('mask', 2)],
  } as never;
  session.timeline = timeline([track('v1', 'video', [media('a', 4, 10, 14, clip)])]);
  session.playhead = 5;
  session.selectedClipIds = ['a'];
  held.session = session;
  const controller = new TimelineController(session, held.engine as never);
  held.timeline = controller;
  const inspector = new Inspector(session, controller, held.engine as never);
  const player = { playing: false, pause: vi.fn(), step: vi.fn() };
  const monitor = mountUi(MaskOverlay as never, { player, covered: false });
  const panel = mountUi(SubjectMask as never, {
    inspector,
    placed: mediaClip(session.timeline, 'a'),
  });
  const work = maskWork(session);
  await vi.waitFor(() => {
    flushSync();
    expect(work.status ?? work.error).not.toBeNull();
  });
  return { server, session, monitor, panel, player, work };
}

const button = (el: Element, name: string) =>
  [...el.querySelectorAll('button')].find(
    (b) => (b.getAttribute('aria-label') ?? b.textContent ?? '').trim() === name
  )!;
const press = (el: Element, name: string) => {
  button(el, name).click();
  flushSync();
};
const text = (el: Element) => el.textContent!.replace(/\s+/g, ' ');
const shows = (el: Element, words: string, timeout = 1000) =>
  vi.waitFor(
    () => {
      flushSync();
      expect(text(el)).toContain(words);
    },
    { timeout }
  );

const LAYER = 'button[aria-label^="Pick the subject on the picture"]';
/** The part of the monitor that takes the marks, drawn at the canvas's own size. */
function layer(monitor: Element): HTMLElement {
  const node = monitor.querySelector<HTMLElement>(LAYER)!;
  node.getBoundingClientRect = () => ({ left: 0, top: 0, width: 1080, height: 1920 }) as DOMRect;
  // jsdom knows no pressed pointer to hold on to.
  node.setPointerCapture = () => {};
  return node;
}
function pointer(node: Element, type: string, x: number, y: number, init: PointerEventInit = {}) {
  const at = { clientX: x, clientY: y, isPrimary: true };
  node.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, ...at, ...init }));
  flushSync();
}
function click(node: Element, x: number, y: number, init: PointerEventInit = {}) {
  pointer(node, 'pointerdown', x, y, init);
  pointer(node, 'pointerup', x, y, init);
}
function key(node: Element, name: string, init: KeyboardEventInit = {}) {
  const press = { key: name, bubbles: true, cancelable: true, ...init };
  node.dispatchEvent(new KeyboardEvent('keydown', press));
  flushSync();
}
type Server = Awaited<ReturnType<typeof open>>['server'];
const sent = <T>(server: Server, route: string) =>
  server.sent.filter((s) => `${s.method} ${s.path}` === route).map((s) => s.body as T);
const finds = (server: Server) => sent<FindMask>(server, FIND);
const follows = (server: Server) => sent<FollowMask>(server, FOLLOW);

beforeEach(() => {
  held.engine.proposeChangeSummary.mockReset().mockResolvedValue({ change: { id: 'x' } });
});
afterEach(() => {
  maskWork(held.session as EditorSession).dispose();
  vi.unstubAllGlobals();
});

describe('asking for a mask', () => {
  it('says why masks are off, in the server’s words, and where to turn them on', async () => {
    const reason = 'AI masks are off: no mask service is set up. Add its address in Settings.';
    const { panel } = await open({ 'GET /api/masks': { ready: false, reason, abilities: null } });
    expect(text(panel)).toContain(reason);
    expect(panel.querySelector('a[href="/settings"]')).not.toBeNull();
    expect(button(panel, 'Pick on the picture')).toBeUndefined();
  });

  it('says that the server could not be asked, and asks again', async () => {
    let up = false;
    const { panel } = await open({
      'GET /api/masks': () => (up ? ready : failure(500, 'internal', 'The store is locked.')),
    });
    expect(panel.querySelector('[role="alert"]')!.textContent).toContain('The store is locked.');
    up = true;
    press(panel, 'Retry');
    await shows(panel, 'Pick on the picture');
  });

  it('sends a click and a shift-click as places in the file’s picture, and tints what was found', async () => {
    const { server, panel, monitor } = await open({ [FIND]: seen });
    expect(monitor.querySelector(LAYER)).toBeNull();
    press(panel, 'Pick on the picture');
    expect(button(panel, 'Pick on the picture').getAttribute('aria-pressed')).toBe('true');
    // The canvas is 1080 by 1920 and the picture 607.5 high: a quarter of the way across and down it.
    click(layer(monitor), 270, 808.125);
    click(layer(monitor), 540, 960, { shiftKey: true });
    await vi.waitFor(() => expect(finds(server)).toHaveLength(2));
    const points = [
      { x: 0.25, y: 0.25, keep: true },
      { x: 0.5, y: 0.5, keep: false },
    ];
    expect(finds(server)[1]).toEqual({
      media_id: 'm1',
      time_us: 11_001_000,
      subjects: [{ object: 1, prompt: { points } }],
    });
    await vi.waitFor(() => {
      flushSync();
      const shape = monitor.querySelector('[data-mask="found"]');
      expect(shape?.getAttribute('d')).toMatch(/^M0.25 0.25/);
    });
    expect(monitor.querySelector('[data-mask="black"]')).toBeNull();
    press(panel, 'Black and white');
    expect(monitor.querySelector('[data-mask="black"]')).not.toBeNull();
  });

  it('takes no mark beside the clip’s picture', async () => {
    const { server, panel, monitor } = await open({ [FIND]: seen });
    press(panel, 'Pick on the picture');
    click(layer(monitor), 540, 100);
    expect(text(monitor)).toContain('That is outside the clip');
    expect(server.writes()).toEqual([]);
  });

  it('draws a box, and sends a word when the model takes words', async () => {
    const words = { ...abilities, prompts: ['points', 'box', 'text'] };
    const { server, panel, monitor } = await open({
      'GET /api/masks': { ...ready, abilities: words },
      [FIND]: seen,
    });
    press(panel, 'Pick on the picture');
    pointer(layer(monitor), 'pointerdown', 270, 808.125);
    pointer(layer(monitor), 'pointermove', 540, 960);
    pointer(layer(monitor), 'pointerup', 540, 960);
    const input = panel.querySelector<HTMLInputElement>('input[type="text"]')!;
    input.value = 'the dog';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    press(panel, 'Find it');
    await vi.waitFor(() => expect(finds(server)).toHaveLength(2));
    expect(finds(server)[1]!.subjects[0]).toEqual({
      object: 1,
      prompt: { box: { x1: 0.25, y1: 0.25, x2: 0.5, y2: 0.5 }, text: 'the dog' },
    });
  });

  it('offers words only for a model that takes them', async () => {
    const { panel } = await open({});
    press(panel, 'Pick on the picture');
    expect(panel.querySelector('input[type="text"]')).toBeNull();
  });

  it('marks from the keyboard alone, and keeps those keys from the player', async () => {
    const { server, session, panel, monitor, work } = await open({ [FIND]: seen });
    press(panel, 'Pick on the picture');
    const leaked = vi.fn();
    window.addEventListener('keydown', leaked);
    const node = layer(monitor);
    expect(document.activeElement).toBe(node);
    // The cross starts in the middle; with Shift a step is a tenth of the canvas's width.
    key(node, 'ArrowRight', { shiftKey: true });
    key(node, 'Enter');
    key(node, 'Enter', { shiftKey: true });
    key(node, 'Backspace');
    await vi.waitFor(() => expect(finds(server)).toHaveLength(3));
    expect(finds(server)[2]!.subjects[0]).toEqual({
      object: 1,
      prompt: { points: [{ x: 0.6, y: 0.5, keep: true }] },
    });
    key(node, 'b');
    key(node, 'ArrowLeft', { shiftKey: true });
    key(node, 'ArrowUp', { shiftKey: true });
    key(node, 'b');
    const clip = session.timeline!.tracks[0]!.clips[0] as MediaClip;
    const box = work.of(clip).marks[0]!.prompts[0]!.prompt.box!;
    expect([box.x1, box.x2, box.y2].map((v) => v.toFixed(3))).toEqual(['0.500', '0.600', '0.500']);
    key(node, 'Escape');
    expect(monitor.querySelector(LAYER)).toBeNull();
    window.removeEventListener('keydown', leaked);
    expect(leaked).not.toHaveBeenCalled();
  });

  it('says it is looking, then that nothing was found', async () => {
    let answer = (_: unknown) => {};
    const { panel, monitor } = await open({
      [FIND]: () => new Promise((resolve) => (answer = resolve)),
    });
    press(panel, 'Pick on the picture');
    click(layer(monitor), 540, 960);
    expect(text(monitor)).toContain('Looking for the subject');
    answer({ time_us: 11_000_000, objects: [{ object: 1, seen: null }] });
    await shows(monitor, 'Nothing was found');
  });

  it('says why a question failed, and asks it again', async () => {
    const busy = 'The mask service is busy. Try again in 20 seconds.';
    const { panel, monitor } = await open({
      [FIND]: (_: unknown, count: number) => (count === 1 ? failure(429, 'busy', busy) : seen),
    });
    press(panel, 'Pick on the picture');
    click(layer(monitor), 540, 960);
    await shows(panel, busy);
    press(panel, 'Retry');
    await vi.waitFor(() => {
      flushSync();
      expect(monitor.querySelector('[data-mask="found"]')).not.toBeNull();
    });
  });
});

describe('following the subject', () => {
  const result = { media_id: 'mask', change_id: 'c1', start_us: 10_000_000, frames: 60 };
  const prompt = { points: [{ x: 0.5, y: 0.5, keep: true }] };
  const marked = async (routes: Record<string, Answer>, clip: Partial<MediaClip> = {}) => {
    const editor = await open({ [FIND]: seen, ...routes }, clip);
    press(editor.panel, clip.subjectMask ? 'Fix from here' : 'Pick on the picture');
    click(layer(editor.monitor), 540, 960);
    return editor;
  };

  it('waits for a mark, then follows the whole clip both ways, and leaves the change to review', async () => {
    const { server, session, panel, monitor } = await open({
      [FIND]: seen,
      [FOLLOW]: { job: job('j1', 'succeeded', result) },
    });
    press(panel, 'Pick on the picture');
    expect(button(panel, 'Mask').disabled).toBe(true);
    expect(text(panel)).toContain('Mark the subject on the picture first.');
    click(layer(monitor), 540, 960);
    press(panel, 'Mask');
    await shows(panel, 'The mask went to Review.');
    expect(follows(server)).toEqual([
      {
        clip_id: 'a',
        branch: 'main',
        direction: 'both',
        quality: 'better',
        use: 'cutout',
        subjects: [{ object: 1, prompts: [{ time_us: 11_001_000, prompt }] }],
      },
    ]);
    // The page itself saved and approved nothing.
    expect(held.engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(server.writes().filter((w) => !w.includes('/masks/'))).toEqual([]);
    // Away from the marked frame, the proposed mask's own picture is the tint.
    session.playhead = 4.5;
    flushSync();
    const shown = monitor.querySelector('[data-mask="followed"]');
    expect(shown?.getAttribute('href')).toBe('/frame/mask?t=0.501');
    press(panel, 'Open Review');
    expect(session.panel).toBe('review');
  });

  it('sends the direction, the quality, the use and the marked range', async () => {
    const { server, session, panel } = await marked({ [FOLLOW]: { job: job('j1', 'queued') } });
    session.range = { start: 4.5, end: 6 };
    flushSync();
    for (const choice of ['Forward', 'Fast', 'Blur or grade this', 'Marked range'])
      press(panel, choice);
    press(panel, 'Mask');
    await vi.waitFor(() => expect(follows(server)).toHaveLength(1));
    expect(follows(server)[0]).toMatchObject({
      direction: 'forward',
      quality: 'fast',
      use: 'effects',
      start_us: 10_500_000,
      end_us: 12_000_000,
    });
  });

  it('does not send more than the service follows at once', async () => {
    const { panel } = await marked({}, { sourceOut: 95 });
    expect(button(panel, 'Mask').disabled).toBe(true);
    expect(text(panel)).toContain('This is 85 seconds of the file, and at most 60');
  });

  it('says that it is waiting and what is happening, and can be cancelled', async () => {
    const running = { ...job('j1', 'running'), message: 'Following, frame 12' };
    const { server, panel } = await marked({
      [FOLLOW]: { job: running },
      'POST /api/jobs/j1/cancel': {},
      'GET /api/jobs/j1': job('j1', 'cancelled'),
    });
    press(panel, 'Mask');
    await shows(panel, 'Following, frame 12');
    expect(text(panel)).toContain('You can go on editing');
    press(panel, 'Cancel');
    await vi.waitFor(() => expect(server.writes()).toContain('POST /api/jobs/j1/cancel'));
    await shows(panel, 'Cancelled. Your marks are kept.', 3000);
  });

  it('says why it failed and keeps the marks', async () => {
    const reason = 'The subject was followed only up to 12.40 seconds into the file: it is hidden.';
    const { panel } = await marked({ [FOLLOW]: { job: job('j1', 'failed', undefined, reason) } });
    press(panel, 'Mask');
    await shows(panel, reason);
    expect(button(panel, 'Mask').disabled).toBe(false);
  });

  it('fixes from here with every mark made before', async () => {
    const { server, session, panel, monitor } = await marked(
      { [FOLLOW]: { job: job('j1', 'succeeded', result) } },
      { subjectMask: { ...worn, use: 'effects' } as never }
    );
    press(panel, 'Mask');
    await shows(panel, 'The mask went to Review.');
    session.playhead = 6;
    flushSync();
    press(panel, 'Fix from here');
    click(layer(monitor), 270, 808.125, { shiftKey: true });
    press(panel, 'Mask');
    await vi.waitFor(() => expect(follows(server)).toHaveLength(2));
    // The mask stays what the clip uses it for.
    expect(follows(server)[1]!.use).toBe('effects');
    const leave = { points: [{ x: 0.25, y: 0.25, keep: false }] };
    expect(follows(server)[1]!.subjects).toEqual([
      {
        object: 1,
        prompts: [
          { time_us: 11_001_000, prompt },
          { time_us: 12_001_000, prompt: leave },
        ],
      },
    ]);
  });
});

describe('a clip that wears a mask', () => {
  const saved = async () => {
    await vi.waitFor(() => expect(held.engine.proposeChangeSummary).toHaveBeenCalled());
    const [, change] = held.engine.proposeChangeSummary.mock.calls.at(-1)!;
    held.engine.proposeChangeSummary.mockClear();
    return change.ops[0].patch.subjectMask;
  };
  const input = (el: Element, name: string) => {
    const label = [...el.querySelectorAll('label')].find((l) => l.textContent?.trim() === name)!;
    return label.querySelector('input') ?? el.querySelector(`[id="${label.htmlFor}"]`)!;
  };

  it('uses it for the rest of the picture', async () => {
    const { panel } = await open({}, { subjectMask: worn as never });
    press(panel, 'Blur or grade the rest');
    expect(await saved()).toEqual({ ...worn, use: 'effects', invert: true });
  });

  it('cuts out everything else', async () => {
    const { panel } = await open({}, { subjectMask: worn as never });
    (input(panel, 'Invert') as HTMLInputElement).click();
    expect(await saved()).toEqual({ ...worn, invert: true });
  });

  it('softens the edge, and takes the mask off', async () => {
    const { panel } = await open({}, { subjectMask: worn as never });
    const soft = input(panel, 'Soft edge (%)') as HTMLInputElement;
    soft.value = '2';
    soft.dispatchEvent(new Event('change', { bubbles: true }));
    expect(await saved()).toEqual({ ...worn, feather: 0.02 });
    press(panel, 'Remove the mask');
    expect(await saved()).toBeNull();
  });

  it('stays usable while masks are off', async () => {
    const { panel } = await open(
      { 'GET /api/masks': { ready: false, reason: 'AI masks are off.', abilities: null } },
      { subjectMask: worn as never }
    );
    expect(button(panel, 'Cut out')).toBeDefined();
    expect(button(panel, 'Fix from here')).toBeUndefined();
  });

  it('says which part of the clip it covers', async () => {
    const { panel } = await open({}, { subjectMask: worn as never });
    expect(text(panel)).toContain('The mask covers 0:00.000 to 0:02.000 of the clip');
  });

  it('names the model, so a stand-in shows as one', async () => {
    const { panel } = await open({
      'GET /api/masks': { ...ready, abilities: { ...abilities, model: 'stand-in-ellipse' } },
    });
    expect(text(panel)).toContain('Masks are made by stand-in-ellipse.');
  });
});
