// @vitest-environment jsdom
// Compound clips from the timeline's own controls: the toolbar, the clip menu, a double-click and the way back out.
import { applyOps, type Timeline as TimelineDoc } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { beforeAll, beforeEach, describe, expect, it, onTestFinished, vi, type Mock } from 'vitest';
import { engine as client } from '#lib/engine/client.js';
import { mountUi } from '#lib/test/mountUi.js';
import { openEditor, type OpenEditor } from '#lib/test/openEditor.js';
import { makeOps } from '#lib/timeline/compound.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import Timeline from './Timeline.svelte';

const fake = vi.hoisted(() => ({
  editor: null as unknown as OpenEditor,
  waveform: vi.fn(async (_mediaId: string, _from: number, _to: number, _points: number) => ({
    peaks: [0.5],
  })),
}));
vi.mock('#lib/editor/session.svelte.js', async (original) => ({
  ...(await original<object>()),
  editorSession: () => fake.editor.session,
}));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => fake.editor.controller }));
vi.mock('#lib/review/review.svelte.js', () => ({ reviewState: () => ({ comparison: null }) }));
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: { on: () => () => {}, subscribe: () => () => {} },
}));
vi.mock('#lib/engine/client.js', () => ({
  engine: {
    workspace: vi.fn(),
    srtUrl: () => '/captions.srt',
    frameUrl: (mediaId: string, time: number) => `/frame/${mediaId}?t=${time}`,
    waveform: fake.waveform,
  },
  engineError: String,
}));

const cut = timeline([
  track('v1', 'video', [media('a', 2, 10, 14), media('b', 6, 20, 24), media('c', 10, 0, 5)]),
]);
const { ops, clipId: ONE } = makeOps(cut, ['a', 'b']);
const withOne = { ...applyOps(cut, ops), version: 'v1' };

beforeAll(() => {
  const Observer = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  vi.stubGlobal('ResizeObserver', Observer);
  HTMLCanvasElement.prototype.getContext = () => null;
});
beforeEach(() => vi.clearAllMocks());

async function open(first: TimelineDoc) {
  const it = (fake.editor = await openEditor(first, vi.mocked(client.workspace) as Mock));
  const el = mountUi(Timeline as never);
  const button = (label: string, root: ParentNode = el) =>
    [...root.querySelectorAll('button')].find((b) => b.textContent?.trim().startsWith(label));
  const press = (label: string, root?: ParentNode) => {
    button(label, root)!.click();
    flushSync();
  };
  const select = (...ids: string[]) => {
    it.session.selectedClipIds = ids;
    flushSync();
  };
  const clip = (id: string) => el.querySelector<HTMLElement>(`[data-clip="${id}"]`);
  const path = () => el.querySelector('nav[aria-label="Open compound clip"]');
  return { ...it, el, button, press, select, clip, path };
}

describe('compound clips in the timeline', () => {
  it('makes one of the selected clips from the toolbar, then offers to open it and take it apart', async () => {
    const page = await open(cut);
    expect(page.button('Compound')!.disabled).toBe(true);
    page.select('a', 'b');
    expect(page.button('Take apart')).toBeUndefined();
    page.press('Compound');
    await vi.waitFor(() => expect(page.head().compounds).toHaveLength(1));
    await vi.waitFor(() => expect(page.button('Take apart')).toBeDefined());
    flushSync();
    page.press('Take apart');
    await vi.waitFor(() =>
      expect(
        page.head().tracks[0].clips.map((c) => [c.timelineIn, 'sourceIn' in c && c.sourceIn])
      ).toEqual([
        [2, 10],
        [6, 20],
        [10, 0],
      ])
    );
  });

  it('draws one with its name and the pictures of what is inside', async () => {
    const page = await open(withOne);
    const one = page.clip(ONE)!;
    expect(one.getAttribute('aria-label')).toMatch(/^Compound clip, compound clip, 8\.00 seconds/);
    const pictures = [...one.querySelectorAll('img')].map((i) => i.getAttribute('src'));
    expect(pictures.length).toBeGreaterThan(0);
    expect(pictures[0]).toMatch(/^\/frame\/m1\?t=1\d/);
    expect(pictures.at(-1)).toMatch(/^\/frame\/m1\?t=2\d/);
  });

  it('draws the sound of what is inside on it', async () => {
    const page = await open(withOne);
    expect(page.clip(ONE)!.querySelector('canvas')).not.toBeNull();
    // Only recordings have peaks to ask for; the second clip inside plays seconds 20 to 24 of one.
    await vi.waitFor(() =>
      expect(
        fake.waveform.mock.calls.some(([id, from, to]) => id === 'm1' && from < 24 && to > 20)
      ).toBe(true)
    );
    expect(fake.waveform.mock.calls.filter(([id]) => id !== 'm1')).toEqual([]);
  });

  it('opens on a double-click, names where it is, and goes back', async () => {
    const page = await open(withOne);
    expect(page.path()).toBeNull();
    page.clip(ONE)!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await vi.waitFor(() => expect(page.session.opened).toHaveLength(1));
    flushSync();
    expect(page.clip('a')).not.toBeNull();
    expect(page.clip(ONE)).toBeNull();
    expect(page.path()!.textContent).toContain('Whole video');
    expect(page.el.textContent).not.toContain('Import SRT');
    page.press('Back', page.path()!);
    await vi.waitFor(() => expect(page.session.opened).toEqual([]));
    flushSync();
    expect(page.clip(ONE)).not.toBeNull();
  });

  it('brings the moment into view when one opens and when it closes', async () => {
    const late = timeline([track('v1', 'video', [media('a', 0, 0, 50), media('b', 500, 0, 9)])]);
    const { ops: steps, clipId } = makeOps(late, ['b']);
    const page = await open({ ...applyOps(late, steps), version: 'v1' });
    page.controller.scrollLeft = 502 * page.controller.pps - 100;
    page.session.seek(502);
    page.session.openCompound(clipId);
    flushSync();
    expect(page.session.playhead).toBe(2);
    expect(page.controller.scrollLeft).toBeLessThanOrEqual(2 * page.controller.pps);
    page.press('Whole video');
    expect(page.session.playhead).toBe(502);
    const x = 502 * page.controller.pps - page.controller.scrollLeft;
    expect(x).toBeGreaterThanOrEqual(0);
    expect(x).toBeLessThanOrEqual(page.controller.viewWidth);
  });

  it('renames the one that is open, and says how many clips an edit inside changes', async () => {
    const twice = applyOps(withOne, [
      {
        op: 'insertClip',
        trackId: 'v1',
        clip: {
          ...withOne.tracks[0].clips.find((c) => c.id === ONE)!,
          id: 'again',
          timelineIn: 20,
        },
      } as never,
    ]);
    const page = await open({ ...twice, version: 'v1' });
    page.session.openCompound(ONE);
    flushSync();
    expect(page.path()!.textContent).toContain('all 2 clips');
    const input = page.path()!.querySelector('input')!;
    expect(input.value).toBe('Compound clip');
    input.value = 'Opening';
    input.dispatchEvent(new Event('change', { bubbles: true }));
    await vi.waitFor(() => expect(page.head().compounds![0].name).toBe('Opening'));
  });

  it('offers what fits it in the clip menu, and nothing that needs a recording', async () => {
    const page = await open(withOne);
    page.session.sourceMediaId = 'm2';
    const labels = (id: string) => {
      page
        .clip(id)!
        .dispatchEvent(
          new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 5, clientY: 5 })
        );
      flushSync();
      return [
        ...document.querySelectorAll('[role="menu"][aria-label="Clip"] [role="menuitem"]'),
      ].map((i) => i.textContent!.replace(/\s+/g, ' ').trim());
    };
    const plain = labels('c').join('|');
    expect(plain).toMatch(/Make a compound clip/);
    expect(plain).toMatch(/Split at shot changes/);
    expect(plain).toMatch(/Replace/);
    const one = labels(ONE).join('|');
    expect(one).toMatch(/Open the compound clip/);
    expect(one).toMatch(/Take the compound clip apart/);
    expect(one).not.toMatch(/Split at shot changes|Replace|Make a compound clip/);
  });

  it('keeps the clip menu inside the window, however tall its wrapped lines make it', async () => {
    const page = await open(withOne);
    const tall = vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(400);
    onTestFinished(() => tall.mockRestore());
    page.clip(ONE)!.dispatchEvent(
      new MouseEvent('contextmenu', {
        bubbles: true,
        cancelable: true,
        clientX: 5,
        clientY: window.innerHeight - 20,
      })
    );
    flushSync();
    const menu = document.querySelector<HTMLElement>('[role="menu"][aria-label="Clip"]')!;
    expect(parseFloat(menu.style.top) + 400).toBeLessThanOrEqual(window.innerHeight);
  });
});
