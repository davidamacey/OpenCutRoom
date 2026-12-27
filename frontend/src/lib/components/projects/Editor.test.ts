// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { applyOps, buildMulticamTimeline, emptyTimeline, makeMediaClip } from '@scarlet/timeline';
import { engine } from '#lib/engine/client.js';
import { openVersionStream } from '#lib/player/stream.js';
import { item } from '#lib/review/itemFixture.js';
import { mountUi } from '#lib/test/mountUi.js';
import type { TimelineController } from '#lib/timeline/controller.svelte.js';
import Editor from './Editor.svelte';

// The other panels have their own tests.
vi.mock('#lib/components/chat/ChatPanel.svelte', () => ({ default: () => {} }));
const held = vi.hoisted(() => ({ timeline: null as TimelineController | null }));
// Stands in the timeline's place to hand the editor's own controller to the tests.
vi.mock('#lib/components/timeline/Timeline.svelte', async () => {
  const { timelineController } = await import('#lib/editor/shared.js');
  return { default: () => void (held.timeline = timelineController()) };
});
vi.mock('#lib/components/transcript/TranscriptPanel.svelte', () => ({ default: () => {} }));
vi.mock('#lib/player/stream.js', () => ({ openVersionStream: vi.fn() }));
vi.mock('#lib/engine/client.js', () => ({
  engine: {
    workspace: vi.fn(),
    workspaceState: vi.fn(),
    media: vi.fn(),
    timeline: vi.fn(),
    branches: vi.fn(),
    proposeChangeSummary: vi.fn(),
    keepEdits: vi.fn(),
    frameUrl: () => '/frame',
    fileUrl: (path: string) => path,
    mediaFileUrl: () => '/source',
  },
  engineError: (e: unknown) => (e as Error).message,
}));

const api = vi.mocked(engine, true);
const stream = { seek: vi.fn(), sourceTime: () => 0, dispose: vi.fn() };

const before = emptyTimeline('p');
before.tracks[0]!.clips = [makeMediaClip('m', 0, 60, 0)];
const head = { ...applyOps(before, [{ op: 'rippleDelete', start: 10, end: 20 }]), version: 'v2' };
const edit = item({ removed: { start: 10, end: 20 }, at: 10, beforeVersion: 'v1' });
const media = { id: 'm', kind: 'video', name: 'beach.mp4', path: 'beach.mp4', duration: 60 };

/** jsdom has no media queries: the test says whether the window is wide. */
let wide = false;
/** The page's one socket, kept for the whole file. */
let socket: WebSocket;
const announce = (...events: object[]) => {
  for (const event of events)
    socket.onmessage!({ data: JSON.stringify({ projectId: 'p', ...event }) } as MessageEvent);
};

beforeEach(() => {
  wide = false;
  vi.clearAllMocks();
  vi.stubGlobal('matchMedia', (query: string) => ({
    media: query,
    matches: wide && query.includes('100rem'),
    addEventListener() {},
    removeEventListener() {},
  }));
  // A socket that never opens; `socket.onmessage` is the engine speaking.
  vi.stubGlobal(
    'WebSocket',
    class {
      static OPEN = 1;
      readyState = 0;
      constructor() {
        socket = this as unknown as WebSocket;
      }
      send() {}
      close() {}
    }
  );
  HTMLMediaElement.prototype.play = () => Promise.resolve();
  HTMLMediaElement.prototype.pause = () => {};
  vi.mocked(openVersionStream).mockReturnValue(
    stream as unknown as ReturnType<typeof openVersionStream>
  );
  api.workspace.mockResolvedValue({
    project: {
      id: 'p',
      name: 'Holiday',
      settings: { fps: 30, width: 1920, height: 1080 },
      media: [media],
    },
    timeline: head,
  } as never);
  api.workspaceState.mockResolvedValue({ edits: { items: [edit], total: 1 } } as never);
  api.media.mockResolvedValue({ media: [media] } as never);
  api.branches.mockResolvedValue({
    branches: [{ name: 'main', head: 'v2', duration: 50 }],
  } as never);
  api.timeline.mockImplementation(((_: string, version: string) =>
    Promise.resolve({ timeline: version === 'v1' ? before : head })) as never);
});

const button = (root: HTMLElement, text: string) => {
  const found = [...root.querySelectorAll('button')].find((b) => b.textContent?.trim() === text);
  if (!found) throw new Error(`no button ${text}`);
  return found;
};

describe('Editor', () => {
  it('opens the cut, lists the media and the edits, plays Before and keeps', async () => {
    const root = mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => {
      expect(root.querySelector('h1')?.textContent).toBe('Holiday');
      expect(root.textContent).toContain('beach.mp4');
      expect(root.textContent).toContain(edit.label);
      expect(openVersionStream).toHaveBeenCalledTimes(1);
    });

    button(root, 'Before').click();
    await vi.waitFor(() => expect(openVersionStream).toHaveBeenCalledTimes(2));
    // The head is the timeline on screen: only the earlier version is read.
    expect(api.timeline.mock.calls).toEqual([['p', 'v1']]);
    expect(vi.mocked(openVersionStream).mock.calls[1]![1]).toMatchObject({
      timeline: before,
      range: { start: 8, end: 23 },
    });
    flushSync();
    expect(root.querySelector('video[aria-label="Before the edit"]')).not.toBeNull();

    button(root, 'Keep').click();
    await vi.waitFor(() => expect(api.keepEdits).toHaveBeenCalled());
    await vi.waitFor(() =>
      expect(root.querySelector('video[aria-label="Before the edit"]')).toBeNull()
    );
  });

  it('drops a clip from the selection once a new version no longer has it', async () => {
    const gone = { ...emptyTimeline('p'), version: 'v3' };
    const root = mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(held.timeline?.base?.version).toBe('v2'));
    const { session } = held.timeline!;
    const clipId = head.tracks[0]!.clips[0]!.id;
    session.selectedClipIds = [clipId];
    flushSync();
    expect(session.selectedClipIds).toEqual([clipId]);
    api.workspace.mockResolvedValue({ project: session.project, timeline: gone } as never);
    await session.refresh();
    flushSync();
    expect(session.selectedClipIds).toEqual([]);
    expect(root.isConnected).toBe(true);
  });

  it('reads the timeline once after a save, for every panel', async () => {
    mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(held.timeline?.base?.version).toBe('v2'));
    await vi.waitFor(() => expect(api.branches).toHaveBeenCalled());
    const counts = () => ({
      workspace: api.workspace.mock.calls.length,
      timeline: api.timeline.mock.calls.length,
      branches: api.branches.mock.calls.length,
    });
    const { session } = held.timeline!;
    const next = {
      project: { ...session.project!, head: 'v3' },
      timeline: { ...head, version: 'v3' },
    };
    const handEdit = {
      id: 'c',
      projectId: 'p',
      description: 'Mute',
      author: { type: 'human', name: 'Ed' },
      state: 'approved',
      createdAt: '2026-01-01T00:00:00Z',
      noteIds: [],
      ranges: [],
      renders: [],
    };
    const before = counts();
    api.proposeChangeSummary.mockImplementation((async () => {
      api.workspace.mockResolvedValue(next as never);
      // The engine announces a save before it answers it.
      announce(
        { type: 'change.updated', change: handEdit },
        { type: 'project.updated', project: next.project },
        { type: 'branches.updated', branches: [{ name: 'main', head: 'v3' }] }
      );
      return { change: { id: 'c', toVersion: 'v3' } };
    }) as never);
    const ops = [
      { op: 'updateTrack' as const, trackId: head.tracks[0]!.id, patch: { muted: true } },
    ];
    expect(await held.timeline!.commit(ops, 'Mute')).toBe(true);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(session.timeline?.version).toBe('v3');
    expect(counts()).toEqual({ ...before, workspace: before.workspace + 1 });
  });

  it('asks before the tab closes only while an edit is saving', async () => {
    mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(held.timeline?.base?.version).toBe('v2'));
    const leave = () => {
      const event = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    };
    expect(leave()).toBe(false);
    let finish = () => {};
    const saving = held.timeline!.inTurn(() => new Promise<void>((resolve) => (finish = resolve)));
    expect(leave()).toBe(true);
    await Promise.resolve();
    finish();
    await saving;
    await vi.waitFor(() => expect(leave()).toBe(false));
  });

  it('closes Before/After on Escape', async () => {
    const root = mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(root.textContent).toContain(edit.label));
    button(root, 'Before').click();
    await vi.waitFor(() =>
      expect(root.querySelector('video[aria-label="Before the edit"]')).not.toBeNull()
    );
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    flushSync();
    expect(root.querySelector('video[aria-label="Before the edit"]')).toBeNull();
  });

  it('starts the first timeline of a project nobody has edited, once', async () => {
    const first = { ...emptyTimeline('p'), version: 'first' };
    let started = false;
    api.workspace.mockImplementation((async () => ({
      project: {
        id: 'p',
        name: 'New',
        head: started ? 'first' : null,
        settings: { fps: 30, width: 1920, height: 1080 },
        media: [],
      },
      timeline: started ? first : null,
    })) as never);
    api.timeline.mockImplementation((async () => {
      started = true;
      return { timeline: first };
    }) as never);
    const root = mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(root.querySelector('h1')?.textContent).toBe('New'));
    await vi.waitFor(() => expect(api.timeline).toHaveBeenCalledWith('p'));
    await vi.waitFor(() => expect(api.workspace.mock.calls.length).toBeGreaterThanOrEqual(2));
    expect(api.timeline).toHaveBeenCalledTimes(1);
  });

  it('keeps the review in a side tab with a count, so the programme monitor has the column', async () => {
    const root = mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(root.textContent).toContain(edit.label));
    const tab = root.querySelector<HTMLButtonElement>('#side-tab-review')!;
    await vi.waitFor(() => expect(tab.textContent?.replace(/\s+/g, ' ').trim()).toBe('Review 1'));
    const review = root.querySelector('section[aria-label="Review"]')!;
    expect(review.closest('#side-panel')).not.toBeNull();
    expect(review.closest('[hidden]')).not.toBeNull();
    tab.click();
    flushSync();
    expect(review.closest('[hidden]')).toBeNull();
  });

  const play = (root: HTMLElement) =>
    root.querySelector<HTMLButtonElement>('section[aria-label="Player"] [aria-label="Play"]')!;

  /** Open the file in the source monitor, as a click in the bin does. */
  async function openSource(root: HTMLElement): Promise<HTMLElement> {
    await vi.waitFor(() => expect(root.textContent).toContain('beach.mp4'));
    const file = [...root.querySelectorAll<HTMLButtonElement>('button')].find(
      (b) => !b.closest('[data-timeline-keys]') && b.textContent?.includes('beach.mp4')
    )!;
    file.click();
    flushSync();
    return root.querySelector<HTMLElement>('[data-testid="source-monitor"]')!;
  }

  it('lays the source over the programme on a narrow window', async () => {
    const root = mountUi(Editor as never, { projectId: 'p' });
    expect(await openSource(root)).not.toBeNull();
    expect(play(root).disabled).toBe(true);
  });

  it('shows the source beside the programme on a wide one, and gives the keys to the one pressed', async () => {
    wide = true;
    const root = mountUi(Editor as never, { projectId: 'p' });
    const source = await openSource(root);
    await vi.waitFor(() => expect(play(root).disabled).toBe(false));
    expect(source.getAttribute('data-active')).toBe('true');
    play(root).dispatchEvent(new MouseEvent('pointerdown', { bubbles: true }));
    flushSync();
    expect(source.getAttribute('data-active')).toBe('false');
    source.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true }));
    flushSync();
    expect(source.getAttribute('data-active')).toBe('true');
  });

  it('offers the camera viewer for synced cameras, and tells it the shuttle speed', async () => {
    const root = mountUi(Editor as never, { projectId: 'p' });
    await vi.waitFor(() => expect(held.timeline?.base?.version).toBe('v2'));
    const { session } = held.timeline!;
    // One video file and no synced cameras: nothing to switch between.
    expect(root.querySelector('#side-tab-cameras')).toBeNull();
    const { timeline } = buildMulticamTimeline('p', [
      { mediaId: 'm', duration: 60, offset: 0 },
      { mediaId: 'n', duration: 60, offset: 0 },
    ]);
    api.workspace.mockResolvedValue({
      project: session.project,
      timeline: { ...timeline, version: 'v3' },
    } as never);
    await session.refresh();
    flushSync();
    expect(root.querySelector('#side-tab-cameras')).not.toBeNull();

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'j' }));
    flushSync();
    expect(session.shuttleRate).toBe(-1);
  });
});
