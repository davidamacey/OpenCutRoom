// @vitest-environment jsdom
import { applyOps, Timeline } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { makeOps } from '#lib/timeline/compound.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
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
      tasks: vi.fn(async (): Promise<{ tasks: unknown[] }> => ({ tasks: [] })),
    },
    events: { send: (() => {}) as (event: unknown) => void },
    session: {
      projectId: 'prj_1',
      project: {
        id: 'prj_1',
        settings: { fps: 30 },
        media: [
          { id: 'med_1', name: 'talk.mp4', kind: 'video', transcriptId: 'trn_1' },
          { id: 'med_2', name: 'other.wav', kind: 'audio' },
        ],
      },
      timeline: {
        version: 'ver_1',
        projectId: 'prj_1',
        tracks: [{ id: 'trk_1', kind: 'video', name: 'V1', muted: false, clips: [clip] }],
      },
      playhead: 0,
      playing: false,
      range: null as unknown,
      sourceMediaId: null as string | null,
      selectedClipIds: [] as string[],
      source: { time: 0, seek: vi.fn() },
      seek: vi.fn(),
      refresh: vi.fn(async () => {}),
    },
  };
});

vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => mocks.session }));
// The editor's one timeline controller, made for each panel opened.
const shared = vi.hoisted(() => ({ timeline: null as unknown }));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => shared.timeline }));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));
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

// The edit queue applies ops itself, which needs the timeline whole, as the engine sends it.
mocks.session.timeline = Timeline.parse(mocks.session.timeline) as never;

const spans = (target: HTMLElement) => [...target.querySelectorAll<HTMLElement>('[data-w]')];
const said = (target: HTMLElement) => spans(target).map((s) => s.textContent);

const timelineNow = () => shared.timeline as TimelineController;

async function open(expected: number) {
  shared.timeline = new TimelineController(
    withPlace(mocks.session) as never,
    mocks.engine as never
  );
  const target = mountUi(TranscriptPanel as never);
  await vi.waitFor(() => expect(spans(target)).toHaveLength(expected));
  return target;
}

function press(node: HTMLElement, init: MouseEventInit = {}) {
  node.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, button: 0, ...init }));
  flushSync();
}

const button = (target: HTMLElement, label: string) =>
  [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === label);
const cutButton = (target: HTMLElement) => button(target, 'Cut')!;

/** Choose the words from place `from` to place `to` and press Cut. */
function cutPassage(target: HTMLElement, from: number, to: number) {
  press(spans(target)[from]);
  press(spans(target)[to], { shiftKey: true });
  cutButton(target).click();
  flushSync();
}

interface Sent {
  fromVersion: string;
  description: string;
  ops: unknown[];
}
const sent = () =>
  (mocks.engine.proposeChangeSummary.mock.calls as unknown as [string, Sent][]).map(([, b]) => b);

/** Saves held until released; each then moves the video on to the next version, or is refused. */
function slowSaves(refuseFirst?: string) {
  const timeline = mocks.session.timeline;
  let release = () => {};
  const gate = new Promise<void>((resolve) => (release = resolve));
  let saves = 0;
  mocks.engine.proposeChangeSummary.mockImplementation(async () => {
    await gate;
    saves += 1;
    if (saves === 1 && refuseFirst) throw new Error(refuseFirst);
    timeline.version = `ver_${saves + 1}`;
    return { change: { id: `chg_${saves}` } };
  });
  return () => release();
}

describe('TranscriptPanel cuts and the edit queue', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.session.sourceMediaId = null;
    mocks.session.timeline.version = 'ver_1';
    mocks.engine.proposeChangeSummary.mockImplementation(async () => ({ change: { id: 'chg_1' } }));
  });

  it('waits for the timeline edit still saving, shows at once and is saved on its version', async () => {
    const target = await open(3);
    const release = slowSaves();
    const mute = timelineNow().commit(
      [{ op: 'updateTrack', trackId: 'trk_1', patch: { muted: false } }],
      'Unmute V1'
    );
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    cutPassage(target, 1, 2);
    await vi.waitFor(() => expect(said(target)).toEqual(['hello']));
    expect(sent()).toHaveLength(1);
    release();
    await mute;
    await vi.waitFor(() => expect(sent()).toHaveLength(2));
    expect(sent()[1]).toMatchObject({
      fromVersion: 'ver_2',
      description: 'Cut “um world”',
      ops: [{ op: 'rippleDelete', start: 2, end: 3.5 }],
    });
    expect(toast.error).not.toHaveBeenCalled();
  });

  it('is not made, and says so, when the edit before it was refused and the words are elsewhere', async () => {
    const target = await open(3);
    const release = slowSaves('the clip moved');
    // Takes the first second out, so the words play a second sooner, if it is saved.
    const earlier = timelineNow().commit([{ op: 'rippleDelete', start: 0, end: 1 }], 'Delete');
    await vi.waitFor(() => expect(said(target)).toEqual(['hello', 'um', 'world']));
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    cutPassage(target, 1, 2);
    release();
    await earlier;
    await vi.waitFor(() => expect(timelineNow().busy).toBe(false));
    expect(toast.error).toHaveBeenCalledWith('the clip moved');
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/^Cut “um world”: not saved\./));
    expect(sent()).toHaveLength(1);
  });

  it('says why a cut was refused, as a timeline edit does', async () => {
    const target = await open(3);
    // A 2xx that kept the change unapplied.
    mocks.engine.proposeChangeSummary.mockResolvedValueOnce({
      change: { id: 'chg_1' },
      notApplied: { reason: new Error('The footage changed.'), currentVersion: 'ver_2' },
    } as never);
    cutPassage(target, 1, 2);
    await vi.waitFor(() => expect(toast.error).toHaveBeenCalledWith('The footage changed.'));
  });
});

describe('TranscriptPanel restoring cut words', () => {
  const clipOf = (id: string, timelineIn: number, sourceIn: number, sourceOut: number) => ({
    ...mocks.session.timeline.tracks[0].clips[0],
    id,
    timelineIn,
    sourceIn,
    sourceOut,
  });
  const { clips } = mocks.session.timeline.tracks[0];
  const whole = clips.slice();

  // "um" (2 to 2.5 s) is cut out; "later" (20 s) is past the end.
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.session.sourceMediaId = 'med_1';
    mocks.session.timeline.version = 'ver_1';
    mocks.engine.proposeChangeSummary.mockImplementation(async () => ({ change: { id: 'chg_1' } }));
    clips.splice(0, 1, clipOf('clp_1', 0, 0, 1.8), clipOf('clp_2', 1.8, 2.8, 10));
  });
  afterEach(() => {
    clips.splice(0, clips.length, ...whole);
    mocks.session.sourceMediaId = null;
  });

  it('offers to restore only where a chosen word is struck through', async () => {
    const target = await open(4);
    press(spans(target)[0]);
    expect(button(target, 'Restore')).toBeUndefined();
    press(spans(target)[1]);
    expect(button(target, 'Restore')).toBeDefined();
    expect(cutButton(target).disabled).toBe(true);
  });

  it('sends the cut back to the engine as a step on the version shown', async () => {
    const target = await open(4);
    press(spans(target)[1]);
    button(target, 'Restore')!.click();
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toMatchObject({
      fromVersion: 'ver_1',
      description: 'Restore “um”',
      ops: [{ op: 'restoreCut', at: 1.8 }],
      reason: HAND_EDIT,
    });
    expect(toast.error).not.toHaveBeenCalled();
  });

  it('saves nothing when an edit before it was refused and the cut is elsewhere', async () => {
    const target = await open(4);
    const release = slowSaves('the clip moved');
    const earlier = timelineNow().commit([{ op: 'rippleDelete', start: 0, end: 1 }], 'Delete');
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    press(spans(target)[1]);
    button(target, 'Restore')!.click();
    release();
    await earlier;
    await vi.waitFor(() => expect(timelineNow().busy).toBe(false));
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/^Restore “um”: not saved\./));
    expect(sent()).toHaveLength(1);
  });

  it('says why words can’t be restored, and sends nothing', async () => {
    clips.splice(1, 1, { ...clipOf('clp_2', 1.8, 0, 5), mediaId: 'med_2' });
    const target = await open(4);
    press(spans(target)[1]);
    button(target, 'Restore')!.click();
    flushSync();
    expect(target.querySelector('[role="alert"]')?.textContent).toContain('source monitor');
    expect(sent()).toHaveLength(0);
  });
});

describe('TranscriptPanel moving words', () => {
  const { clips } = mocks.session.timeline.tracks[0];
  const whole = clips.slice();

  // Two paragraphs: "hello um world" and, from later in the recording, "later".
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.session.sourceMediaId = null;
    mocks.session.timeline.version = 'ver_1';
    mocks.engine.proposeChangeSummary.mockImplementation(async () => ({ change: { id: 'chg_1' } }));
    clips.splice(
      0,
      1,
      { ...whole[0], sourceOut: 4 },
      {
        ...whole[0],
        id: 'clp_2',
        timelineIn: 4,
        sourceIn: 19,
        sourceOut: 22,
      }
    );
  });
  afterEach(() => {
    clips.splice(0, clips.length, ...whole);
    mocks.session.sourceMediaId = null;
  });

  /** The pointer over `node`, in the half of it the numbers say: each box is 100 px square at 0. */
  function pointer(type: string, node: Element, at = 0) {
    node.getBoundingClientRect = () => ({ left: 0, top: 0, width: 100, height: 100 }) as DOMRect;
    node.dispatchEvent(
      new MouseEvent(type, { bubbles: true, button: 0, buttons: 1, clientX: at, clientY: at })
    );
    flushSync();
  }
  const handles = (target: HTMLElement) => [...target.querySelectorAll('[data-handle]')];
  const selected = (target: HTMLElement) =>
    spans(target)
      .filter((s) => s.hasAttribute('data-selected'))
      .map((s) => s.textContent);

  it('moves the paragraph with Alt+Down, saved as one change, and back with Alt+Up', async () => {
    const release = slowSaves();
    const target = await open(4);
    press(spans(target)[1]);
    const key = (name: string) => {
      const event = new KeyboardEvent('keydown', { key: name, altKey: true, bubbles: true });
      target.querySelector('[role="textbox"]')!.dispatchEvent(event);
      flushSync();
    };
    key('ArrowDown');
    expect(said(target)).toEqual(['later', 'hello', 'um', 'world']);
    // Still chosen where they are now, so the next press moves them on.
    expect(selected(target)).toEqual(['hello', 'um', 'world']);
    key('ArrowUp');
    expect(said(target)).toEqual(['hello', 'um', 'world', 'later']);
    release();
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
    expect(sent()[0]).toMatchObject({
      fromVersion: 'ver_1',
      description: 'Move “hello um world”',
      reason: HAND_EDIT,
    });
  });

  it('moves a paragraph dragged by its handle to the line shown', async () => {
    const target = await open(4);
    const [first, second] = target.querySelectorAll('[data-from]');
    pointer('pointerdown', handles(target)[1], 200);
    pointer('pointermove', first, 10);
    expect(first.getAttribute('data-line')).toBe('above');
    expect(second.hasAttribute('data-line')).toBe(false);
    pointer('pointerup', first, 10);
    expect(said(target)).toEqual(['later', 'hello', 'um', 'world']);
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
  });

  it('moves chosen words dragged into another sentence', async () => {
    const target = await open(4);
    press(spans(target)[0]);
    press(spans(target)[1], { shiftKey: true });
    pointer('pointerdown', spans(target)[0], 0);
    pointer('pointermove', spans(target)[2], 90);
    expect(spans(target)[3].hasAttribute('data-drop')).toBe(true);
    pointer('pointerup', spans(target)[2], 90);
    expect(said(target)).toEqual(['world', 'hello', 'um', 'later']);
    expect(selected(target)).toEqual(['hello', 'um']);
    await vi.waitFor(() => expect(sent()).toHaveLength(1));
  });

  it('takes a press on chosen words that goes nowhere as a click', async () => {
    const target = await open(4);
    press(spans(target)[0]);
    press(spans(target)[2], { shiftKey: true });
    pointer('pointerdown', spans(target)[1], 5);
    pointer('pointerup', spans(target)[1], 5);
    expect(selected(target)).toEqual(['um']);
    expect(sent()).toHaveLength(0);
  });

  it('says why a move can’t be made, and sends nothing', async () => {
    const [track] = mocks.session.timeline.tracks as { locked?: boolean }[];
    track.locked = true;
    try {
      const target = await open(4);
      press(spans(target)[0]);
      button(target, 'Move down')!.click();
      flushSync();
      expect(target.querySelector('[role="alert"]')?.textContent).toContain('is locked');
      expect(sent()).toHaveLength(0);
    } finally {
      delete track.locked;
    }
  });

  it('offers no moves in a recording’s own words', async () => {
    mocks.session.sourceMediaId = 'med_1';
    const target = await open(4);
    press(spans(target)[0]);
    expect(handles(target)).toHaveLength(0);
    expect(button(target, 'Move down')).toBeUndefined();
  });
});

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

  it('shows what is said inside a compound clip, and cuts it where it is heard', async () => {
    const whole = mocks.session.timeline;
    const { ops } = makeOps(whole as never, ['clp_1']);
    mocks.session.timeline = applyOps(whole as never, ops) as never;
    try {
      const target = await open(3);
      expect(said(target)).toEqual(['hello', 'um', 'world']);
      press(spans(target)[1]);
      [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Cut')!.click();
      await vi.waitFor(() => expect(mocks.engine.proposeChangeSummary).toHaveBeenCalled());
      const [, body] = mocks.engine.proposeChangeSummary.mock.lastCall as unknown as [
        string,
        { ops: unknown[] },
      ];
      expect(body.ops).toEqual([{ op: 'rippleDelete', start: 2, end: 2.5 }]);
    } finally {
      mocks.session.timeline = whole;
    }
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

const job = (state: string, id = 'tsk_1') => ({
  id,
  projectId: 'prj_1',
  kind: 'transcribe',
  state,
  context: { mediaId: 'med_2' },
});
const tell = (event: Record<string, unknown>) => {
  mocks.events.send({ projectId: 'prj_1', ...event });
  flushSync();
};

describe('TranscriptPanel: a transcription under way', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // A recording without words yet, shown in the source monitor.
    mocks.session.sourceMediaId = 'med_2';
    mocks.engine.tasks.mockResolvedValue({ tasks: [] });
  });

  it('is offered again for a file that has a transcript, and shown until the new one is done', async () => {
    mocks.session.sourceMediaId = 'med_1';
    const target = await open(4);
    await vi.waitFor(() => expect(mocks.engine.tasks).toHaveBeenCalled());
    button(target, 'Transcribe again')!.click();
    flushSync();
    expect(mocks.engine.transcribe).toHaveBeenCalledWith('med_1');
    expect(target.textContent).toContain('Transcribing');
    expect(button(target, 'Transcribe again')).toBeUndefined();
    // The words already there stay readable meanwhile.
    expect(spans(target)).toHaveLength(4);
    tell({ type: 'task.updated', task: { ...job('done'), context: { mediaId: 'med_1' } } });
    expect(button(target, 'Transcribe again')).toBeDefined();
  });

  it('says why transcribing again failed', async () => {
    mocks.session.sourceMediaId = 'med_1';
    mocks.engine.transcribe.mockRejectedValueOnce(new Error('the engine stopped'));
    const target = await open(4);
    button(target, 'Transcribe again')!.click();
    await vi.waitFor(() =>
      expect(target.querySelector('[role="alert"]')?.textContent).toContain('the engine stopped')
    );
    expect(button(target, 'Transcribe again')).toBeDefined();
  });

  it('cannot be asked for again with no transcriber set up', async () => {
    mocks.session.sourceMediaId = 'med_1';
    mocks.engine.settings.mockResolvedValueOnce({ transcriptionAvailable: false });
    const target = await open(4);
    await vi.waitFor(() => expect(button(target, 'Transcribe again')!.disabled).toBe(true));
    expect(target.querySelector('a[href="/settings"]')).not.toBeNull();
  });

  it('is still shown after a reload, from the engine', async () => {
    mocks.engine.tasks.mockResolvedValue({ tasks: [job('running')] });
    const target = await open(0);
    await vi.waitFor(() => expect(target.textContent).toContain('Transcribing'));
    expect(button(target, 'Transcribe')).toBeUndefined();
    expect(mocks.engine.tasks).toHaveBeenCalledWith('prj_1');
  });

  it('goes by the newest request for a file, and an old failure raises no error', async () => {
    mocks.engine.tasks.mockResolvedValue({ tasks: [job('failed', 'tsk_2'), job('running')] });
    const target = await open(0);
    await vi.waitFor(() => expect(mocks.engine.tasks).toHaveBeenCalled());
    expect(button(target, 'Transcribe')).toBeDefined();
    expect(target.textContent).not.toContain('Transcription failed');
  });

  it('is not brought back by a list older than the event that ended it', async () => {
    let answer = (_: { tasks: unknown[] }) => {};
    mocks.engine.tasks.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const target = await open(0);
    tell({ type: 'task.updated', task: job('done') });
    answer({ tasks: [job('running')] });
    await new Promise((resolve) => setTimeout(resolve, 0));
    flushSync();
    expect(button(target, 'Transcribe')).toBeDefined();
  });

  it('is read again after a reconnect, so a missed end is seen', async () => {
    mocks.engine.tasks.mockResolvedValue({ tasks: [job('running')] });
    const target = await open(0);
    await vi.waitFor(() => expect(target.textContent).toContain('Transcribing'));
    mocks.engine.tasks.mockResolvedValue({ tasks: [job('done')] });
    tell({ type: 'project.subscribed' });
    await vi.waitFor(() => expect(button(target, 'Transcribe')).toBeDefined());
  });
});
