// @vitest-environment jsdom
import { buildMulticamTimeline, type TimelineOp } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { asset } from '#lib/timeline/testFixtures.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { HAND_EDIT } from '#lib/timeline/handEdit.js';
import MulticamPanel from './MulticamPanel.svelte';

const mocks = vi.hoisted(() => ({
  session: null as unknown as Record<string, unknown>,
  timeline: null as unknown,
  chat: null as unknown as { send: ReturnType<typeof vi.fn> } & Record<string, unknown>,
}));
vi.mock('#lib/editor/session.svelte.js', () => ({
  editorSession: () => withPlace(mocks.session as object),
}));
vi.mock('#lib/editor/shared.js', () => ({
  timelineController: () => mocks.timeline,
  chatStore: () => mocks.chat,
}));
vi.mock('#lib/engine/client.js', () => ({
  engine: { mediaFileUrl: (id: string, proxy: boolean) => `/${id}/${proxy ? 'proxy' : 'file'}` },
  engineError: (e: Error) => e.message,
}));

const synced = (ids: string[]) =>
  buildMulticamTimeline(
    'p1',
    ids.map((mediaId) => ({ mediaId, name: `Cam ${mediaId}`, duration: 60, offset: 0 }))
  ).timeline;

let engine: { proposeChangeSummary: ReturnType<typeof vi.fn> };
let play: ReturnType<typeof vi.spyOn>;

function open(ids: string[], timeline: unknown = synced(ids), extra: object = {}) {
  mocks.session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      settings: { fps: 30, width: 1920, height: 1080 },
      media: ids.map((id) => asset(id, 60)),
    },
    timeline,
    panel: 'cameras',
    playhead: 10,
    playing: false,
    shuttleRate: 1,
    selectedClipIds: [],
    catchUp: vi.fn(async () => {}),
    refresh: vi.fn(async () => {}),
    ...extra,
  };
  engine = {
    proposeChangeSummary: vi.fn(async () => ({ change: { id: 'chg', toVersion: 'v2' } })),
  };
  mocks.timeline = new TimelineController(
    withPlace(mocks.session as object) as never,
    engine as never
  );
  return mountUi(MulticamPanel as never);
}

const cameras = (el: Element) => [
  ...el.querySelectorAll<HTMLButtonElement>('button[aria-label^="Cut to "]'),
];
const press = (key: string, extra: KeyboardEventInit = {}, on: EventTarget = document.body) => {
  on.dispatchEvent(
    new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...extra })
  );
  flushSync();
};
const saved = () =>
  engine.proposeChangeSummary.mock.calls as unknown as [
    string,
    { ops: TimelineOp[]; reason: string; description: string },
  ][];
/** Long enough for a queued save to have left. */
const settle = () => new Promise((done) => setTimeout(done));

beforeEach(() => {
  play = vi.spyOn(HTMLMediaElement.prototype, 'play').mockImplementation(async () => {});
  vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {});
  vi.spyOn(HTMLMediaElement.prototype, 'load').mockImplementation(() => {});
  mocks.chat = {
    send: vi.fn(async () => ({})),
    hostsLoaded: true,
    hosts: [
      {
        id: 'h',
        online: true,
        agents: [{ id: 'ollama', installed: true, loggedIn: true, models: ['qwen'] }],
      },
    ],
  };
});
afterEach(() => vi.restoreAllMocks());

describe('MulticamPanel', () => {
  it('shows each camera from its preview copy, muted, and marks the one on screen', () => {
    const el = open(['wide', 'host']);
    const videos = [...el.querySelectorAll('video')];
    expect(videos.map((v) => [v.getAttribute('src'), v.muted])).toEqual([
      ['/wide/proxy', true],
      ['/host/proxy', true],
    ]);
    expect(cameras(el).map((b) => b.getAttribute('aria-pressed'))).toEqual(['true', 'false']);
  });

  it('saves a click on a camera as a hand edit', async () => {
    const el = open(['wide', 'host']);
    cameras(el)[1]!.click();
    await settle();
    expect(saved()).toHaveLength(1);
    expect(saved()[0]![1]).toMatchObject({ reason: HAND_EDIT, description: 'Cut to Cam host' });
    expect(saved()[0]![1].ops.length).toBeGreaterThan(0);
  });

  it('cuts to the camera whose number is pressed', async () => {
    open(['wide', 'host', 'guest']);
    press('3');
    await settle();
    expect(saved()[0]![1].description).toBe('Cut to Cam guest');
  });

  it('leaves a number alone in a field, with Ctrl, on another tab and past the last camera', async () => {
    const el = open(['wide', 'host']);
    const field = el.appendChild(document.createElement('input'));
    press('2', {}, field);
    press('2', { ctrlKey: true });
    press('5');
    await settle();
    open(['wide', 'host'], undefined, { panel: 'chat' });
    press('2');
    await settle();
    expect(saved()).toEqual([]);
  });

  it('shows nine cameras at most and plays four of them', () => {
    const ids = Array.from({ length: 11 }, (_, i) => `c${i + 1}`);
    const el = open(ids, synced(ids), { playing: true });
    expect(cameras(el)).toHaveLength(9);
    expect(play).toHaveBeenCalledTimes(4);
  });

  it('loads no picture while another tab is open', () => {
    const el = open(['wide', 'host'], undefined, { panel: 'chat' });
    expect(el.querySelectorAll('video')).toHaveLength(0);
  });

  it('asks the assistant to sync the chosen videos when the cameras are not synced', async () => {
    const el = open(['wide', 'host', 'broll'], null);
    const boxes = [...el.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    boxes[2]!.click();
    flushSync();
    [...el.querySelectorAll('button')].find((b) => b.textContent?.includes('Sync'))!.click();
    await vi.waitFor(() => expect(mocks.session.panel).toBe('chat'));
    const [text, run, place] = mocks.chat.send.mock.calls[0]!;
    expect(text).toContain('timeline_sync_multicam');
    expect(text).toContain('media id host');
    expect(text).not.toContain('broll');
    expect(run).toMatchObject({ agent: 'ollama' });
    expect(place).toMatchObject({ range: null, clipIds: [] });
  });
});
