// @vitest-environment jsdom
import { Timeline as TimelineSchema } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { reactive } from '#lib/test/watch.svelte.js';
import { mountUi } from '#lib/test/mountUi.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { rebind, resetAll } from '#lib/timeline/shortcutGroups.js';
import { adjustment, asset, caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
import Timeline from './Timeline.svelte';

const fake = vi.hoisted(() => ({
  session: null as unknown as Record<string, unknown>,
  review: { comparison: null as unknown },
  controller: null as unknown,
  engine: {
    proposeChangeSummary: vi.fn(),
    timeline: vi.fn(),
    waveform: vi.fn(),
    frameUrl: (mediaId: string, time: number) => `/frame/${mediaId}?t=${time}`,
    srtUrl: () => '/captions.srt',
  },
}));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => withPlace(fake.session) }));
vi.mock('#lib/engine/client.js', () => ({ engine: fake.engine, engineError: String }));
vi.mock('#lib/review/review.svelte.js', () => ({ reviewState: () => fake.review }));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => fake.controller }));

const tl = TimelineSchema.parse(
  timeline([
    track('v1', 'video', [media('a', 0, 10, 14), media('b', 5, 20, 24)]),
    track('c1', 'caption', [caption('c', 1, 3, '<b>spoken</b>')]),
  ])
);

beforeAll(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  // jsdom has no showModal.
  HTMLDialogElement.prototype.showModal ??= function () {};
  HTMLDialogElement.prototype.close ??= function () {};
  // jsdom draws nothing.
  HTMLCanvasElement.prototype.getContext = () => null;
});

beforeEach(() => {
  fake.review.comparison = null;
  fake.engine.timeline.mockReset();
  fake.engine.proposeChangeSummary.mockReset().mockResolvedValue({ change: { id: 'x' } });
  fake.engine.waveform.mockReset().mockResolvedValue({ peaks: [0.5] });
  fake.session = {
    projectId: 'p1',
    project: { id: 'p1', head: 'v1', settings: { fps: 30 }, media: [asset('m1', 100)] },
    timeline: tl,
    error: null,
    playhead: 2,
    playing: false,
    selectedClipIds: [],
    range: null,
    seek: vi.fn(),
    refresh: vi.fn().mockResolvedValue(undefined),
  };
  fake.controller = new TimelineController(fake.session as never, fake.engine as never);
});

const key = (k: string) => window.dispatchEvent(new KeyboardEvent('keydown', { key: k }));

describe('clicking in the timeline, as in Final Cut', () => {
  const at = (type: string, clientX: number, clientY = 0, extra: MouseEventInit = {}) =>
    new MouseEvent(type, { clientX, clientY, button: 0, buttons: 1, bubbles: true, ...extra });
  const down = (el: Element, x: number, y = 0, extra: MouseEventInit = {}) =>
    el.dispatchEvent(at('pointerdown', x, y, extra));
  const move = (x: number, y = 0) => window.dispatchEvent(at('pointermove', x, y));
  const up = (x: number, y = 0) => {
    window.dispatchEvent(at('pointerup', x, y, { buttons: 0 }));
    flushSync();
  };
  const laneNamed = (el: Element, name: string) =>
    el.querySelector(`[data-lane][aria-label="${name}"]`)!;
  /** jsdom lays nothing out: give each lane 40 px, top to bottom. */
  const layOut = (el: Element) => {
    [...el.querySelectorAll('[data-lane]')].forEach((node, i) => {
      node.getBoundingClientRect = () => ({ top: i * 40, bottom: i * 40 + 40 }) as DOMRect;
    });
  };

  it('moves the playhead on a click in an empty lane and clears the selection', () => {
    const el = mountUi(Timeline as never);
    fake.session.selectedClipIds = ['a'];
    down(laneNamed(el, 'A1'), 150);
    up(150);
    expect(fake.session.seek).toHaveBeenLastCalledWith(3);
    expect(fake.session.selectedClipIds).toEqual([]);
  });

  it('selects the clips a drag over empty space draws a box round, and leaves the playhead', () => {
    const el = mountUi(Timeline as never);
    layOut(el);
    // Lanes: c1, V2, v1, A1, A2. From A2 at 12 s up to v1 at 2 s.
    down(laneNamed(el, 'A2'), 600, 180);
    move(100, 100);
    flushSync();
    expect(el.querySelector('[data-testid="marquee"]')).not.toBeNull();
    expect(fake.session.selectedClipIds).toEqual(['a', 'b']);
    up(100, 100);
    expect(el.querySelector('[data-testid="marquee"]')).toBeNull();
    expect(fake.session.selectedClipIds).toEqual(['a', 'b']);
    expect(fake.session.seek).not.toHaveBeenCalled();
  });

  it('adds to the selection when the box is drawn with Shift', () => {
    const el = mountUi(Timeline as never);
    layOut(el);
    fake.session.selectedClipIds = ['c'];
    down(laneNamed(el, 'A2'), 600, 180, { shiftKey: true });
    move(400, 100);
    up(400, 100);
    expect(fake.session.selectedClipIds).toEqual(['c', 'b']);
  });

  it('scrubs on a drag along the ruler', () => {
    const el = mountUi(Timeline as never);
    const ruler = el.querySelector('[role="slider"][aria-label="Playhead"]')!;
    // jsdom has no active pointer to capture.
    (ruler as HTMLElement).setPointerCapture = () => {};
    down(ruler, 50);
    ruler.dispatchEvent(at('pointermove', 150));
    expect(fake.session.seek).toHaveBeenLastCalledWith(3);
    expect(el.querySelector('[data-testid="marquee"]')).toBeNull();
  });

  it('moves the playhead from a gap and selects the gap', () => {
    const el = mountUi(Timeline as never);
    const gap = el.querySelector<HTMLButtonElement>('[aria-label^="Gap from"]')!;
    down(gap, 210);
    up(210);
    gap.click();
    flushSync();
    expect(fake.session.seek).toHaveBeenLastCalledWith(4.2);
    expect(gap.getAttribute('aria-pressed')).toBe('true');
  });

  it('does not select the gap a box drawn from it ends on', () => {
    const el = mountUi(Timeline as never);
    layOut(el);
    const gap = el.querySelector<HTMLButtonElement>('[aria-label^="Gap from"]')!;
    down(gap, 210, 100);
    move(100, 100);
    up(100, 100);
    gap.click();
    flushSync();
    expect(gap.getAttribute('aria-pressed')).toBe('false');
    expect(fake.session.selectedClipIds).toEqual(['a']);
  });

  it('selects a clip clicked and moves the playhead to the point clicked', () => {
    const el = mountUi(Timeline as never);
    const clip = el.querySelector('[data-clip="a"]')!;
    down(clip, 100);
    clip.dispatchEvent(at('pointerup', 101));
    flushSync();
    expect(fake.session.selectedClipIds).toEqual(['a']);
    expect(fake.session.seek).toHaveBeenLastCalledWith(2);
  });

  it('leaves the playhead where it is when a clip is dragged', () => {
    const el = mountUi(Timeline as never);
    const clip = el.querySelector('[data-clip="a"]')!;
    down(clip, 100);
    clip.dispatchEvent(at('pointerup', 180));
    expect(fake.session.seek).not.toHaveBeenCalled();
  });

  /** The view scrolled `px` to the right: everything in the content moves left on screen. */
  const scrolled = (el: HTMLElement, px: number) => {
    const at = (left: number) => () => ({ left, top: 0, bottom: 0 }) as DOMRect;
    el.querySelector<HTMLElement>('.select-none')!.getBoundingClientRect = at(-px);
    el.querySelector<HTMLElement>('[data-clip="b"]')!.getBoundingClientRect = at(250 - px);
  };

  it('moves a dragged clip with the content when the view scrolls under a still pointer', async () => {
    const el = mountUi(Timeline as never);
    scrolled(el, 0);
    const clip = el.querySelector('[data-clip="b"]')!;
    down(clip, 300);
    move(350);
    scrolled(el, 200);
    const view = el.querySelector<HTMLElement>('.select-none')!.parentElement!;
    view.dispatchEvent(new Event('scroll'));
    clip.dispatchEvent(at('pointerup', 350));
    flushSync();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    // 50 px of pointer and 200 px of scroll, at 50 px a second.
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops).toMatchObject([
      { op: 'moveClip', clipId: 'b', timelineIn: 10 },
    ]);
    expect(fake.session.seek).not.toHaveBeenCalled();
  });

  it('drags from where the clip was pressed when the view was scrolled already', async () => {
    const el = mountUi(Timeline as never);
    scrolled(el, 200);
    const clip = el.querySelector('[data-clip="b"]')!;
    down(clip, 60);
    move(110);
    up(110);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops).toMatchObject([
      { op: 'moveClip', clipId: 'b', timelineIn: 6 },
    ]);
  });

  it('follows the mouse with the playhead while skimming is on, not otherwise', () => {
    const el = mountUi(Timeline as never);
    const lane = laneNamed(el, 'A1');
    const hover = (x: number) => lane.dispatchEvent(at('pointermove', x, 0, { buttons: 0 }));
    hover(150);
    expect(fake.session.seek).not.toHaveBeenCalled();
    key('s');
    hover(150);
    expect(fake.session.seek).toHaveBeenLastCalledWith(3);
    fake.session.playing = true;
    hover(250);
    expect(fake.session.seek).toHaveBeenLastCalledWith(3);
  });

  it('turns the view to a playhead that jumped out of it while paused', () => {
    // What withPlace would add can't be defined on a state object, so it is given here.
    const place = { version: tl.version, playhead: 2, range: null, clipIds: [] };
    const added = {
      opened: [],
      openedNames: [],
      shown: tl,
      place,
      closeCompound() {},
      seekVideo() {},
    };
    const session = reactive({ ...fake.session, ...added }) as typeof fake.session;
    fake.session = session;
    fake.controller = new TimelineController(session as never, fake.engine as never);
    mountUi(Timeline as never);
    const controller = fake.controller as TimelineController;
    flushSync();
    session.playhead = 20;
    flushSync();
    // jsdom lays nothing out, so the view has no width: centring is the playhead itself.
    expect(controller.scrollLeft).toBe(20 * controller.pps);
  });

  it('scrolls the track headers with the lanes, whichever of the two is scrolled', () => {
    const el = mountUi(Timeline as never);
    const lanes = el.querySelector<HTMLElement>('.select-none')!.parentElement!;
    const headers = lanes.previousElementSibling as HTMLElement;
    // jsdom lays nothing out: a scroll position that stops at 40, as a short view's would.
    for (const view of [lanes, headers]) {
      let top = 0;
      Object.defineProperty(view, 'scrollTop', {
        get: () => top,
        set: (y: number) => (top = Math.min(y, 40)),
      });
    }
    lanes.scrollTop = 39;
    lanes.dispatchEvent(new Event('scroll'));
    expect(headers.scrollTop).toBe(39);
    headers.scrollTop = 10;
    headers.dispatchEvent(new Event('scroll'));
    expect(lanes.scrollTop).toBe(10);
  });

  it('cuts a clip clicked with the blade tool, and neither drags nor seeks', async () => {
    const el = mountUi(Timeline as never);
    key('b');
    flushSync();
    expect(el.querySelector('[role="radio"][aria-checked="true"]')?.textContent?.trim()).toBe(
      'Blade'
    );
    const clip = el.querySelector('[data-clip="a"]')!;
    down(clip, 75);
    clip.dispatchEvent(at('pointerup', 75));
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops).toMatchObject([
      { op: 'splitClip', clipId: 'a', at: 1.5 },
    ]);
    expect(fake.session.seek).not.toHaveBeenCalled();
  });

  it('gives the transport keys back to the programme on a press in the timeline', () => {
    fake.session.sourceFocused = true;
    const el = mountUi(Timeline as never);
    down(laneNamed(el, 'A1'), 150);
    expect(fake.session.sourceFocused).toBe(false);
  });
});

describe('with no timeline', () => {
  const retry = (el: HTMLElement) =>
    [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Try again')!;

  it('starts the first timeline again on Try again', async () => {
    fake.session.timeline = null;
    fake.engine.timeline.mockResolvedValue({ timeline: tl });
    const el = mountUi(Timeline as never);
    retry(el).click();
    await vi.waitFor(() => expect(fake.engine.timeline).toHaveBeenCalledWith('p1'));
    await vi.waitFor(() => expect(fake.session.refresh).toHaveBeenCalled());
  });

  it('reads the project again when that is what failed', () => {
    fake.session.timeline = null;
    fake.session.error = 'Engine down.';
    const el = mountUi(Timeline as never);
    expect(el.textContent).toContain('Engine down.');
    retry(el).click();
    expect(fake.session.refresh).toHaveBeenCalledTimes(1);
    expect(fake.engine.timeline).not.toHaveBeenCalled();
  });
});

describe('importing captions over others', () => {
  const pick = async (el: HTMLElement) => {
    const input = el.querySelector<HTMLInputElement>('input[type="file"]')!;
    const file = new File(['00:00:01,000 --> 00:00:02,000\nhi'], 'a.srt');
    Object.defineProperty(input, 'files', { value: [file] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
    await vi.waitFor(() => {
      flushSync();
      expect(el.querySelector('dialog[aria-label="Import captions"]')).not.toBeNull();
    });
  };
  const press = (el: HTMLElement, name: string) => {
    [...el.querySelectorAll<HTMLButtonElement>('dialog button')]
      .find((b) => b.textContent?.trim() === name)!
      .click();
    flushSync();
  };

  it('asks, and replaces the ones there are', async () => {
    const el = mountUi(Timeline as never);
    await pick(el);
    press(el, 'Replace');
    expect(el.querySelector('dialog')).toBeNull();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    const { ops } = fake.engine.proposeChangeSummary.mock.calls[0][1];
    expect(ops.map((o: { op: string }) => o.op)).toEqual(['removeClip', 'addClip']);
  });

  it('changes nothing on Cancel', async () => {
    const el = mountUi(Timeline as never);
    await pick(el);
    press(el, 'Cancel');
    expect(el.querySelector('dialog')).toBeNull();
    expect(fake.engine.proposeChangeSummary).not.toHaveBeenCalled();
  });
});

describe('Timeline', () => {
  it('draws the default lanes, the clips and their pictures and sound', () => {
    const el = mountUi(Timeline as never);
    const lanes = [...el.querySelectorAll('[data-lane]')].map((l) => l.getAttribute('aria-label'));
    expect(lanes).toEqual(['c1', 'V2', 'v1', 'A1', 'A2']);
    expect(el.querySelectorAll('[data-clip]')).toHaveLength(3);
    expect(el.querySelector('img')?.getAttribute('src')).toContain('/frame/m1');
    expect(fake.engine.waveform).toHaveBeenCalled();
    expect(el.querySelector('[aria-label^="Gap from"]')).not.toBeNull();
  });

  it('shows caption text as text', () => {
    const el = mountUi(Timeline as never);
    expect(el.querySelector('[data-clip="c"]')?.textContent).toContain('<b>spoken</b>');
    expect(el.querySelector('[data-clip="c"] b')).toBeNull();
  });

  it('splits at the playhead on C', async () => {
    mountUi(Timeline as never);
    key('c');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops[0]).toMatchObject({
      op: 'splitClip',
      clipId: 'a',
      at: 2,
    });
  });

  it('selects the clip pressed and leaves typing alone', () => {
    const el = mountUi(Timeline as never);
    const clip = el.querySelector<HTMLButtonElement>('[data-clip="a"]')!;
    clip.click();
    flushSync();
    expect(fake.session.selectedClipIds).toEqual(['a']);
    const input = el.appendChild(document.createElement('input'));
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    expect(fake.engine.proposeChangeSummary).not.toHaveBeenCalled();
  });

  it('runs a changed key, but not while typing', async () => {
    rebind('blade', 'h');
    const el = mountUi(Timeline as never);
    const input = el.appendChild(document.createElement('input'));
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'h', bubbles: true }));
    expect(fake.engine.proposeChangeSummary).not.toHaveBeenCalled();
    key('h');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    resetAll();
  });

  it('leaves Delete to the media bin when focus is there', async () => {
    const el = mountUi(Timeline as never);
    el.querySelector<HTMLButtonElement>('[data-clip="a"]')!.click();
    flushSync();
    const bin = document.body.appendChild(document.createElement('section'));
    bin.setAttribute('aria-label', 'Media');
    const file = bin.appendChild(document.createElement('button'));
    file.focus();
    file.dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    await Promise.resolve();
    expect(fake.engine.proposeChangeSummary).not.toHaveBeenCalled();
    bin.remove();
  });

  it('does not split the hidden cut while Before/After covers the player', async () => {
    fake.review.comparison = { side: 'before' };
    mountUi(Timeline as never);
    key('b');
    await Promise.resolve();
    expect(fake.engine.proposeChangeSummary).not.toHaveBeenCalled();
  });

  it('picks the ripple tool on T and shows it in the toolbar', () => {
    const el = mountUi(Timeline as never);
    key('t');
    flushSync();
    expect(el.querySelector('[role="radio"][aria-checked="true"]')?.textContent?.trim()).toBe(
      'Ripple'
    );
  });

  it('locks a track from its header', async () => {
    const el = mountUi(Timeline as never);
    el.querySelector<HTMLButtonElement>('[aria-label="Lock v1"]')!.click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops).toEqual([
      { op: 'updateTrack', trackId: 'v1', patch: { locked: true } },
    ]);
  });

  it('draws the clips of a locked track as locked, with no edges to drag', () => {
    fake.session.timeline = TimelineSchema.parse(
      timeline([{ ...track('v1', 'video', [media('a', 0, 10, 14)]), locked: true }])
    );
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    const clip = el.querySelector('[data-clip="a"]')!;
    expect(clip.getAttribute('aria-label')).toContain('locked');
    expect(clip.querySelector('[data-edge]')).toBeNull();
  });

  it('marks a clip’s opacity keys where they are, leaving out those trimmed off', () => {
    const keys = [-1, 1, 2.5, 9].map((time) => ({ time, opacity: 0.5, ease: 'linear' as const }));
    fake.session.timeline = TimelineSchema.parse(
      timeline([track('v1', 'video', [media('a', 0, 10, 14, { opacityKeyframes: keys })])])
    );
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    const marks = [...el.querySelectorAll<HTMLElement>('[data-clip="a"] [data-opacity-key]')];
    expect(marks.map((m) => m.style.left)).toEqual(['50px', '125px']);
    expect(el.querySelector('[data-clip="a"]')?.getAttribute('aria-label')).toContain(
      '2 opacity keys'
    );
  });

  it('marks the times a clip’s effect settings are keyed, once each', () => {
    const keys = (...times: number[]) => times.map((time) => ({ time, value: 1, ease: 'linear' }));
    const effects = [
      { type: 'color', params: {}, keyframes: { saturation: keys(1, 2.5), contrast: keys(1, 9) } },
      { type: 'vignette', params: {}, keyframes: { amount: keys(-1) } },
      { type: 'brightness', params: {}, enabled: false, keyframes: { value: keys(3) } },
    ];
    fake.session.timeline = TimelineSchema.parse(
      timeline([track('v1', 'video', [media('a', 0, 10, 14, { effects } as never)])])
    );
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    const marks = [...el.querySelectorAll<HTMLElement>('[data-clip="a"] [data-effect-key]')];
    expect(marks.map((m) => m.style.left)).toEqual(['50px', '125px']);
    expect(el.querySelector('[data-clip="a"]')?.getAttribute('aria-label')).toContain(
      '2 effect keys'
    );
  });

  const press = (el: Element, name: string) =>
    [...el.querySelectorAll('button')]
      .find((b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name)!
      .click();

  it('adds an adjustment clip over the selected clip from the toolbar, and selects it', async () => {
    const el = mountUi(Timeline as never);
    (fake.controller as TimelineController).select('b');
    [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Adjustment')!.click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    const { ops, description } = fake.engine.proposeChangeSummary.mock.calls[0]![1];
    expect(description).toBe('Add an adjustment clip');
    const clip = ops.at(-1).clip;
    expect(clip).toMatchObject({ kind: 'adjustment', timelineIn: 5, timelineOut: 9 });
    expect(fake.session.selectedClipIds).toEqual([clip.id]);
  });

  it('names what an adjustment clip does, and marks its keyed settings', () => {
    fake.session.timeline = TimelineSchema.parse({
      ...tl,
      tracks: [
        ...tl.tracks,
        track('v2', 'video', [
          adjustment('look', 0, 4, {
            effects: [
              {
                type: 'vignette',
                params: { amount: 0.3 },
                enabled: true,
                keyframes: { amount: [{ time: 2, value: 0.5, ease: 'linear' }] },
              },
            ],
          }),
          adjustment('bare', 5, 6, { effects: [] }),
          adjustment('graded', 7, 8, {
            effects: ['color', 'grade', 'videoDenoise'].map((type) => ({
              type,
              params: {},
              enabled: true,
            })),
          }),
        ]),
      ],
    });
    const el = mountUi(Timeline as never);
    const named = (id: string) =>
      el.querySelector(`[data-clip="${id}"]`)!.getAttribute('aria-label');
    expect(named('look')).toBe('Adjustment: Vignette, 4.00 seconds, 1 effect key');
    expect(named('bare')).toBe('Adjustment: no effects yet, 1.00 seconds');
    // By the names the inspector sets them under.
    expect(named('graded')).toMatch(
      /^Adjustment: Colour correction, Colour grade, Reduce picture noise,/
    );
  });

  it('flags the markers on the ruler and goes to one', () => {
    fake.session.timeline = {
      ...tl,
      markers: [{ id: 'k', time: 3, kind: 'chapter', text: 'Sea' }],
    };
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    const flag = el.querySelector<HTMLElement>('[data-marker="k"]')!;
    expect(flag.style.left).toBe('150px');
    press(el, 'Chapter marker at 0:03.000: Sea');
    expect(fake.session.seek).toHaveBeenCalledWith(3);
  });

  it('adds a chapter marker at the playhead from the markers list', async () => {
    const el = mountUi(Timeline as never);
    press(el, 'Markers');
    flushSync();
    const kind = el.querySelector<HTMLSelectElement>('dialog select')!;
    kind.value = 'chapter';
    kind.dispatchEvent(new Event('change', { bubbles: true }));
    const text = el.querySelector<HTMLInputElement>('dialog input')!;
    text.value = 'Sea';
    text.dispatchEvent(new Event('input', { bubbles: true }));
    press(el, 'Add marker here');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops).toMatchObject([
      { op: 'addMarker', marker: { time: 2, kind: 'chapter', text: 'Sea' } },
    ]);
  });

  it('adds a marker at the playhead on M', async () => {
    mountUi(Timeline as never);
    key('m');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].ops).toMatchObject([
      { op: 'addMarker', marker: { time: 2, kind: 'note' } },
    ]);
  });

  it('lists the marker keys in the shortcuts sheet and names the marker kinds', () => {
    fake.session.timeline = { ...tl, markers: [{ id: 'k', time: 2, kind: 'todo', text: 'Fix' }] };
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    key('?');
    flushSync();
    expect(el.querySelector('dialog')?.textContent).toContain('Go to the next marker');
    (fake.controller as TimelineController).shortcutsOpen = false;
    flushSync();
    key('m');
    flushSync();
    const kind = el.querySelector<HTMLSelectElement>('dialog select')!;
    expect([...kind.options].map((o) => o.textContent)).toEqual(['Note', 'Chapter', 'To-do']);
  });

  it('sets a track level typed in dB', async () => {
    const el = mountUi(Timeline as never);
    const field = el.querySelector<HTMLInputElement>(
      '[aria-label="Level and pan of v1"] input[inputmode="decimal"]'
    )!;
    expect(field.value).toBe('0.0');
    field.value = '-6';
    field.dispatchEvent(new Event('change', { bubbles: true }));
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    const op = fake.engine.proposeChangeSummary.mock.calls[0][1].ops[0];
    expect(op).toMatchObject({ op: 'updateTrack', trackId: 'v1' });
    expect(op.patch.volume).toBeCloseTo(0.501, 3);
  });

  it('opens the clip menu on a right click, and links from it', async () => {
    fake.session.timeline = TimelineSchema.parse(
      timeline([
        track('v1', 'video', [media('a', 0, 10, 14)]),
        track('a1', 'audio', [media('s', 0, 0, 4, { mediaId: 'other' })]),
      ])
    );
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    fake.session.selectedClipIds = ['a', 's'];
    el.querySelector('[data-clip="a"]')!.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 50, clientY: 60 })
    );
    flushSync();
    const items = [
      ...document.querySelectorAll('[role="menu"][aria-label="Clip"] [role="menuitem"]'),
    ];
    expect(
      items.map((i) => i.textContent?.replace(/\s+/g, ' ').trim().split(' Ctrl')[0])
    ).toContain('Link');
    (items[0] as HTMLButtonElement).click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].description).toBe('Link clips');
  });

  it('detaches the sound from the clip menu, which closes first', async () => {
    fake.session.timeline = TimelineSchema.parse(
      timeline([track('v1', 'video', [media('a', 0, 10, 14)])])
    );
    fake.controller = new TimelineController(fake.session as never, fake.engine as never);
    const el = mountUi(Timeline as never);
    el.querySelector('[data-clip="a"]')!.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 50, clientY: 60 })
    );
    flushSync();
    press(document.body, 'Detach sound to its own track');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.proposeChangeSummary.mock.calls[0][1].description).toBe('Detach sound');
  });

  it('shows whether a track is hidden with an eye, not the words On and Off', () => {
    const el = mountUi(Timeline as never);
    const hide = el.querySelector('[aria-label="Hide v1"]')!;
    expect(hide.querySelector('svg')).not.toBeNull();
    expect(hide.textContent?.trim()).toBe('');
  });

  it('on a phone, keeps the track name and moves the switches into the track’s popover', () => {
    const el = mountUi(Timeline as never);
    for (const [track, names] of [
      ['v1', ['Lock', 'Solo', 'Mute', 'Hide']],
      ['c1', ['Lock', 'Hide']],
    ] as const) {
      for (const name of names) {
        const [inline, popped] = el.querySelectorAll(`[aria-label="${name} ${track}"]`);
        expect(inline.closest('.max-md\\:hidden')).not.toBeNull();
        expect(popped.closest('[popover]')).not.toBeNull();
        expect(popped.closest('.md\\:hidden')).not.toBeNull();
      }
    }
    // A caption track has nothing to mix, so its popover is only the phone's.
    const captions = el.querySelector('button[popovertarget][aria-label="Settings of c1"]')!;
    expect(captions.classList.contains('md:hidden')).toBe(true);
  });
});
