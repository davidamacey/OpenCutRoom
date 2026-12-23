// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { HAND_EDIT } from '#lib/timeline/handEdit.js';
import TranscriptPanel from './TranscriptPanel.svelte';

const mocks = vi.hoisted(() => {
  const clip = {
    id: 'clp_1',
    kind: 'media',
    mediaId: 'med_1',
    timelineIn: 0,
    sourceIn: 0,
    sourceOut: 10,
    speed: 1,
    enabled: true,
    volume: 1,
  };
  const words = ['hello', 'um', 'world', 'later'].map((text, i) => ({
    text,
    // The last word is past the clip: the video leaves it out.
    start: i === 3 ? 20 : i + 1,
    end: i === 3 ? 21 : i + 1.5,
  }));
  return {
    engine: {
      transcript: vi.fn(async () => ({
        id: 'trn_1',
        mediaId: 'med_1',
        segments: [{ id: 'seg_1', start: 1, end: 21, text: 'hello um world later', words }],
      })),
      proposeChangeSummary: vi.fn(async () => ({ change: { id: 'chg_1' } })),
      transcribe: vi.fn(async () => ({ task: {} })),
      settings: vi.fn(async () => ({ transcriptionAvailable: true })),
    },
    events: { send: (() => {}) as (event: unknown) => void },
    session: {
      projectId: 'prj_1',
      project: {
        id: 'prj_1',
        media: [
          { id: 'med_1', name: 'talk.mp4', kind: 'video', transcriptId: 'trn_1' },
          { id: 'med_2', name: 'other.wav', kind: 'audio' },
        ],
      },
      timeline: {
        version: 'ver_1',
        tracks: [{ id: 'trk_1', kind: 'video', muted: false, clips: [clip] }],
      },
      playhead: 0,
      playing: false,
      range: null as unknown,
      sourceMediaId: null as string | null,
      source: { time: 0, seek: vi.fn() },
      seek: vi.fn(),
      refresh: vi.fn(async () => {}),
    },
  };
});

vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => mocks.session }));
vi.mock('#lib/engine/client.js', () => ({
  engine: mocks.engine,
  engineError: (e: Error) => e.message,
}));
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: {
    subscribe: () => () => {},
    on: (handler: (event: unknown) => void) => {
      mocks.events.send = handler;
      return () => {};
    },
  },
}));

const spans = (target: HTMLElement) => [...target.querySelectorAll<HTMLElement>('[data-w]')];
const said = (target: HTMLElement) => spans(target).map((s) => s.textContent);

async function open(expected: number) {
  const target = mountUi(TranscriptPanel as never);
  await vi.waitFor(() => expect(spans(target)).toHaveLength(expected));
  return target;
}

function press(node: HTMLElement, init: MouseEventInit = {}) {
  node.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0, ...init }));
  flushSync();
}

describe('TranscriptPanel', () => {
  it('links to Settings instead of offering to transcribe with no transcriber set up', async () => {
    mocks.engine.settings.mockResolvedValueOnce({ transcriptionAvailable: false });
    mocks.session.sourceMediaId = 'med_2';
    const target = await open(0);
    const transcribe = () =>
      [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Transcribe')!;
    await vi.waitFor(() => expect(transcribe().disabled).toBe(true));
    expect(target.querySelector('a[href="/settings"]')).not.toBeNull();
    mocks.session.sourceMediaId = null;
  });

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.session.sourceMediaId = null;
  });

  it("shows the cut's words, seeks on a press and cuts the chosen passage", async () => {
    const target = await open(3);
    expect(said(target)).toEqual(['hello', 'um', 'world']);
    press(spans(target)[1]);
    expect(mocks.session.seek).toHaveBeenCalledWith(2);
    press(spans(target)[2], { shiftKey: true });
    expect(spans(target).map((s) => s.hasAttribute('data-selected'))).toEqual([false, true, true]);
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Cut')!.click();
    await vi.waitFor(() => expect(mocks.session.refresh).toHaveBeenCalled());
    expect(mocks.engine.proposeChangeSummary).toHaveBeenCalledWith('prj_1', {
      fromVersion: 'ver_1',
      ops: [{ op: 'rippleDelete', start: 2, end: 3.5 }],
      description: 'Cut “um world”',
      autoApprove: true,
      reason: HAND_EDIT,
    });
  });

  it("strikes a recording's words the video leaves out, and offers to transcribe", async () => {
    mocks.session.sourceMediaId = 'med_1';
    const target = await open(4);
    expect(spans(target).map((s) => s.classList.contains('line-through'))).toEqual([
      false,
      false,
      false,
      true,
    ]);
  });

  it('marks search matches', async () => {
    const target = await open(3);
    const search = target.querySelector<HTMLInputElement>('input[type="search"]')!;
    search.value = 'world';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    expect(spans(target)[2].hasAttribute('data-match')).toBe(true);
    expect(target.textContent).toContain('1 of 1');
  });

  it('in the recording view, seeks the source monitor to the word and follows its time', async () => {
    mocks.session.sourceMediaId = 'med_1';
    mocks.session.source.time = 3.2;
    const target = await open(4);
    expect(spans(target)[2].hasAttribute('data-current')).toBe(true);
    press(spans(target)[3]);
    // Source seconds of "later", which the cut leaves out: the timeline playhead cannot reach it.
    expect(mocks.session.source.seek).toHaveBeenCalledWith(20);
    expect(mocks.session.seek).not.toHaveBeenCalled();
    mocks.session.source.time = 0;
  });

  it('says in plain words that transcription is not set up, and links to Settings', async () => {
    const target = await open(3);
    mocks.events.send({
      type: 'task.updated',
      projectId: 'prj_1',
      task: {
        kind: 'transcribe',
        state: 'failed',
        context: { mediaId: 'med_2' },
        error: 'transcription provider "none" is not configured',
      },
    });
    flushSync();
    const alert = target.querySelector('[role="alert"]')!;
    expect(alert.textContent).toContain('Transcription is not set up.');
    expect(alert.textContent).not.toContain('provider');
    expect(alert.querySelector('a')?.getAttribute('href')).toBe('/settings');
  });

  it('keeps two voices that overlap apart, under their tracks, and cuts only the chosen words', async () => {
    const { tracks } = mocks.session.timeline;
    const before = tracks.slice();
    // The same recording again on a track above, its "later" playing over "hello um world".
    tracks.push({
      id: 'trk_2',
      name: 'V2',
      kind: 'video',
      muted: false,
      clips: [{ ...before[0].clips[0], id: 'clp_2', timelineIn: 1.2, sourceIn: 20, sourceOut: 22 }],
    } as never);
    (before[0] as { name?: string }).name = 'V1';
    try {
      const target = await open(4);
      expect(said(target)).toEqual(['hello', 'um', 'world', 'later']);
      const headings = [...target.querySelectorAll('[data-track]')].map((h) => h.textContent);
      expect(headings).toEqual(['V1', 'V2']);
      // The last word of one voice and the first of the other: the stretch of each, not all that lies between.
      press(spans(target)[2]);
      press(spans(target)[3], { shiftKey: true });
      [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Cut')!.click();
      await vi.waitFor(() => expect(mocks.engine.proposeChangeSummary).toHaveBeenCalled());
      const sent = mocks.engine.proposeChangeSummary.mock.calls[0] as unknown[];
      expect((sent[1] as { ops: unknown[] }).ops).toEqual([
        { op: 'rippleDelete', start: 3, end: 3.5 },
        { op: 'rippleDelete', start: 1.2, end: 2.2 },
      ]);
    } finally {
      tracks.splice(1);
    }
  });
});
