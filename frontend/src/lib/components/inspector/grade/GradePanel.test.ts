// @vitest-environment jsdom
import { Effect, Grade, Timeline } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { gradeClipboard } from '#lib/inspector/gradeClipboard.svelte.js';
import { readStills } from '#lib/inspector/gradeStills.js';
import { Inspector } from '#lib/inspector/inspector.svelte.js';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { asset, media, timeline, track } from '#lib/timeline/testFixtures.js';
import GradePanel from './GradePanel.svelte';

const engine = vi.hoisted(() => ({
  proposeChangeSummary: vi.fn(),
  timelinePictures: vi.fn(),
  hosts: vi.fn(),
  createTask: vi.fn(),
}));
vi.mock('#lib/engine/client.js', () => ({ engine, engineError: (e: Error) => e.message }));

const LUT = { type: 'lut', params: { file: 'w' }, enabled: true };
const BLUR = { type: 'blur', params: { sigma: 3 }, enabled: true };
const grade = (params: Grade, enabled = true) => ({ type: 'grade', params, enabled });
/** A look as the assistant could leave it, with keys the page has no drag for. */
const ASSISTANT: Grade = {
  exposure: 0.333333,
  gain: [0.9, 1.05, 3.9],
  curves: {
    rgb: [
      [0, 0.05],
      [0.5, 0.5501],
    ],
  },
  hues: [{ hue: 210, width: 25, shift: -8 }],
  qualifier: { luma: [0.1, 0.9] },
  mask: {
    keyframes: [
      { time: 10, box: [0.1, 0.1, 0.4, 0.5] },
      { time: 14, box: [0.3, 0.2, 0.6, 0.6] },
    ],
  },
};

let controller: TimelineController;
let inspector: Inspector;

/** The panel on clip `b` (4 to 8 s of the cut, source 10 to 14 s), with `a` before it. */
function open({
  a = [] as unknown[],
  b = [] as unknown[],
  selected = ['b'],
  playhead = 5,
} = {}): HTMLElement {
  const cut = Timeline.parse(
    timeline([
      track('v1', 'video', [
        media('a', 0, 0, 4, { effects: a } as never),
        media('b', 4, 10, 14, { effects: b } as never),
      ]),
    ])
  );
  const session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      settings: { fps: 30, width: 1920, height: 1080 },
      media: [asset('m1', 100)],
    },
    timeline: cut,
    playhead,
    playing: false,
    selectedClipIds: selected,
    range: null,
    seek: vi.fn(),
    refresh: vi.fn().mockResolvedValue(undefined),
  };
  controller = new TimelineController(withPlace(session) as never, engine as never);
  inspector = new Inspector(session as never, controller, engine as never);
  return mountUi(GradePanel as never, {
    inspector,
    get placed() {
      return inspector.target('picture');
    },
  });
}

beforeEach(() => {
  localStorage.clear();
  gradeClipboard.held = null;
  // Never answered: each edit stays laid on the timeline shown, so the next builds on it.
  engine.proposeChangeSummary.mockReset().mockReturnValue(new Promise(() => {}));
  engine.timelinePictures.mockReset().mockResolvedValue({ pictures: [{ time: 5, jpeg: 'QUJD' }] });
  engine.hosts.mockReset().mockResolvedValue({
    hosts: [
      {
        online: true,
        agents: [{ id: 'claude', installed: true, loggedIn: true, models: ['m'], model: 'm' }],
      },
    ],
  });
  engine.createTask.mockReset().mockResolvedValue({});
});

const effects = (id = 'b') => {
  const found = controller.base!.tracks[0]!.clips.find((c) => c.id === id)!;
  return (found as { effects: Effect[] }).effects;
};
/** The grade of layer `layer` of clip `b` as shown now, checked against the engine's schema. */
function now(layer = 0): Grade {
  const params = effects().filter((e) => e.type === 'grade')[layer]?.params ?? {};
  const checked = Grade.safeParse(params);
  expect(checked.error?.issues ?? []).toEqual([]);
  return params as Grade;
}

function field(el: HTMLElement, label: string): HTMLInputElement {
  const found = [...el.querySelectorAll('label')].find(
    (l) => (l.querySelector('.label')?.textContent ?? l.textContent)?.trim() === label
  );
  if (!found) throw new Error(`No field ${label}`);
  return (
    found.htmlFor
      ? [...el.querySelectorAll('input')].find((i) => i.id === found.htmlFor)
      : found.querySelector('input, select')
  ) as HTMLInputElement;
}

/** jsdom lays nothing out and tracks no pointers: a 100 px square that takes capture. */
function lay(node: Element) {
  node.getBoundingClientRect = () => ({ left: 0, top: 0, width: 100, height: 100 }) as DOMRect;
  (node as HTMLElement).setPointerCapture = () => {};
}

function fire(node: Element, event: Event) {
  node.dispatchEvent(event);
  flushSync();
}

function set(el: HTMLElement, label: string, value: string) {
  const input = field(el, label);
  input.value = value;
  fire(input, new Event('change', { bubbles: true }));
}

function tick(el: HTMLElement, label: string) {
  field(el, label).click();
  flushSync();
}

const button = (el: HTMLElement, name: string) => {
  const found = [...el.querySelectorAll<HTMLElement>('button, [role="button"]')].find(
    (b) =>
      (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name ||
      b.getAttribute('aria-label')?.startsWith(`${name}:`)
  );
  if (!found) throw new Error(`No button ${name}`);
  return found as HTMLButtonElement;
};

const press = (el: HTMLElement, name: string) => {
  button(el, name).click();
  flushSync();
};

function arrow(node: Element, key: string) {
  fire(node, new KeyboardEvent('keydown', { key, bubbles: true }));
  fire(node, new KeyboardEvent('keyup', { key, bubbles: true }));
}

describe('every control writes a grade the engine takes', () => {
  it('sets the primary corrections and leaves neutral ones out', () => {
    const el = open();
    const controls: [string, keyof Grade, number][] = [
      ['Exposure (stops)', 'exposure', 1.5],
      ['Warmth', 'warmth', -0.4],
      ['Tint', 'tint', 0.2],
      ['Contrast', 'contrast', 1.3],
      ['Saturation', 'saturation', 0],
      ['Protect shadows', 'shadowRolloff', 0.5],
      ['Strength', 'mix', 0.7],
    ];
    for (const [label, key, value] of controls) {
      set(el, label, String(value));
      expect(now()[key]).toBe(value);
    }
    set(el, 'Exposure (stops)', '99');
    expect(now().exposure).toBe(3);
    set(el, 'Exposure (stops)', '0');
    expect(now()).not.toHaveProperty('exposure');
    expect(effects()).toHaveLength(1);
  });

  it.each(['Lift', 'Gamma', 'Gain', 'Offset', 'Shadows', 'Midtones', 'Highlights'])(
    'moves the %s wheel by keys, pointer, level and channel',
    (label) => {
      const el = open();
      const key = label.toLowerCase() as 'lift';
      const base = label === 'Gamma' || label === 'Gain' ? 1 : 0;
      arrow(button(el, `${label} wheel`), 'ArrowRight');
      const [r, g, b] = now()[key]!;
      expect(r).toBeGreaterThan(base);
      expect(g).toBeLessThan(base);
      expect(b).toBe(g);
      press(el, `Centre the ${label} wheel`);
      expect(now()).not.toHaveProperty(key);

      const disc = button(el, `${label} wheel`);
      lay(disc);
      for (const type of ['pointerdown', 'pointermove', 'pointerup']) {
        fire(disc, new MouseEvent(type, { bubbles: true, clientX: 100, clientY: 50 }));
      }
      expect(now()[key]![0]).toBeGreaterThan(base);
      press(el, `Centre the ${label} wheel`);

      set(el, `${label} level`, String(base + 0.1));
      expect(now()[key]).toEqual([base + 0.1, base + 0.1, base + 0.1]);
      set(el, `${label} blue`, String(base - 0.05));
      expect(now()[key]![2]).toBeCloseTo(base - 0.05);
    }
  );

  it('draws a curve: a point added, moved and removed, per channel', () => {
    const el = open();
    press(el, 'Add a point');
    expect(now().curves).toEqual({ rgb: [[0.5, 0.5]] });
    arrow(button(el, 'Point 1'), 'ArrowUp');
    expect(now().curves!.rgb).toEqual([[0.5, 0.51]]);
    [...el.querySelectorAll<HTMLButtonElement>('[role="radio"]')]
      .find((r) => r.textContent?.trim() === 'Red')!
      .click();
    flushSync();
    press(el, 'Add a point');
    expect(now().curves!.red).toEqual([[0.5, 0.5]]);
    fire(button(el, 'Point 1'), new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }));
    expect(now().curves).toEqual({ rgb: [[0.5, 0.51]] });

    const plot = el.querySelector<SVGElement>('[data-curve-plot]')!;
    lay(plot);
    fire(plot, new MouseEvent('pointerdown', { bubbles: true, clientX: 20, clientY: 90 }));
    fire(plot, new MouseEvent('pointermove', { bubbles: true, clientX: 30, clientY: 60 }));
    fire(plot, new MouseEvent('pointerup', { bubbles: true, clientX: 30, clientY: 60 }));
    expect(now().curves!.red).toEqual([[0.3, 0.4]]);
    press(el, 'Straighten');
    expect(now().curves).toEqual({ rgb: [[0.5, 0.51]] });
  });

  it('adds, sets and removes a hue band', () => {
    const el = open();
    press(el, 'Add a hue band');
    const controls: [string, string, number][] = [
      ['Band 1 hue', 'hue', 200],
      ['Band 1 half-width', 'width', 40],
      ['Band 1 shift', 'shift', -20],
      ['Band 1 saturation', 'saturation', 1.4],
      ['Band 1 luminance', 'luminance', 0.2],
      ['Band 1 softness', 'softness', 0.5],
    ];
    for (const [label, key, value] of controls) {
      set(el, label, String(value));
      expect(now().hues![0]).toHaveProperty(key, value);
    }
    press(el, 'Remove band 1');
    expect(effects()).toEqual([]);
  });

  it('selects by hue, saturation and brightness', () => {
    const el = open();
    tick(el, 'Select by colour or brightness');
    expect(now().qualifier).toEqual({ hue: 0, width: 30 });
    set(el, 'Selected hue', '120');
    set(el, 'Selected half-width', '45');
    set(el, 'Selection softness', '0.4');
    tick(el, 'Select everything else');
    tick(el, 'By saturation');
    set(el, 'Saturation from', '0.3');
    tick(el, 'By brightness');
    set(el, 'Brightness to', '0.6');
    expect(now().qualifier).toEqual({
      hue: 120,
      width: 45,
      softness: 0.4,
      invert: true,
      saturation: [0.3, 1],
      luma: [0, 0.6],
    });
    tick(el, 'By hue');
    expect(now().qualifier).not.toHaveProperty('width');
    tick(el, 'Select by colour or brightness');
    expect(effects()).toEqual([]);
  });

  it('places a window and shapes it', () => {
    const el = open();
    tick(el, 'Limit to a window');
    expect(now().mask).toEqual({ box: [0.25, 0.25, 0.75, 0.75], shape: 'ellipse' });
    set(el, 'Left (%)', '10');
    set(el, 'Top (%)', '20');
    set(el, 'Right (%)', '60');
    set(el, 'Bottom (%)', '70');
    set(el, 'Feather (%)', '35');
    tick(el, 'Grade outside the window');
    [...el.querySelectorAll<HTMLButtonElement>('[role="radio"]')]
      .find((r) => r.textContent?.trim() === 'Rectangle')!
      .click();
    flushSync();
    expect(now().mask).toEqual({
      box: [0.1, 0.2, 0.6, 0.7],
      shape: 'rect',
      feather: 0.35,
      invert: true,
    });
    tick(el, 'Limit to a window');
    expect(effects()).toEqual([]);
  });
});

describe('a grade made elsewhere', () => {
  const made = [LUT, grade(ASSISTANT), BLUR, grade({ tint: 0.1 }, false)];

  it('opens and is left exactly as it was until a control is changed', () => {
    const el = open({ b: made });
    // Touching a wheel or a curve point without moving it changes nothing.
    fire(button(el, 'Gain wheel'), new KeyboardEvent('keyup', { key: 'Tab', bubbles: true }));
    fire(button(el, 'Point 2'), new KeyboardEvent('keyup', { key: 'Tab', bubbles: true }));
    set(el, 'Contrast', '1');
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
    expect(effects()).toEqual(made);
    expect(el.textContent).toContain('2 keys, source seconds 10 to 14');

    set(el, 'Contrast', '1.2');
    expect(effects()).toEqual([LUT, grade({ ...ASSISTANT, contrast: 1.2 }), BLUR, made[3]]);
  });

  it('edits the other correction and turns it on', () => {
    const el = open({ b: made });
    [...el.querySelectorAll<HTMLButtonElement>('[role="radio"]')]
      .find((r) => r.textContent?.trim() === '2')!
      .click();
    flushSync();
    expect(field(el, 'This correction is on').checked).toBe(false);
    tick(el, 'This correction is on');
    expect(effects()).toEqual([LUT, made[1], BLUR, grade({ tint: 0.1 })]);
  });

  it('keeps a tracked window’s box when tracking is stopped', () => {
    const el = open({ b: [grade(ASSISTANT)] });
    press(el, 'Stop tracking, keep this box');
    // One second into the clip is source second 11, a quarter of the way between the keys.
    expect(now().mask).toEqual({ box: [0.15, 0.125, 0.45, 0.525] });
  });

  it('warns of a selection saved as the picture, and takes it off', () => {
    const el = open({ b: [grade({ qualifier: { luma: [0, 0.5] }, matte: true })] });
    expect(el.textContent).toContain('the film would show it');
    press(el, 'Turn it off');
    expect(now()).toEqual({ qualifier: { luma: [0, 0.5] } });
  });
});

describe('reset, copy and paste', () => {
  it('removes the effect on reset', () => {
    const el = open({ b: [LUT, grade({ exposure: 1 }), BLUR] });
    press(el, 'Reset this correction');
    expect(effects()).toEqual([LUT, BLUR]);
  });

  it('adds a second correction without touching the first', () => {
    const el = open({ b: [grade({ exposure: 1 })] });
    press(el, 'Add a correction');
    expect(field(el, 'Exposure (stops)').value).toBe('0');
    set(el, 'Saturation', '0.5');
    expect(effects()).toEqual([grade({ exposure: 1 }), grade({ saturation: 0.5 })]);
  });

  it('pastes a copied grade onto every selected clip, keeping their other effects', () => {
    const first = open({ a: [BLUR, grade({ warmth: 0.4 })], selected: ['a'] });
    press(first, 'Copy grade');
    const el = open({
      a: [grade({ tint: 1 })],
      b: [LUT, grade({ exposure: 1 }), BLUR],
      selected: ['a', 'b'],
    });
    press(el, 'Paste onto 2 clips');
    expect(effects('a')).toEqual([grade({ warmth: 0.4 })]);
    expect(effects('b')).toEqual([LUT, grade({ warmth: 0.4 }), BLUR]);
  });
});

describe('the still of the paused frame', () => {
  const asked = (call = 0) => engine.timelinePictures.mock.calls[call]![1];

  it('is drawn while a control moves, and saved only when it is let go', async () => {
    const el = open({ b: [LUT] });
    expect(engine.timelinePictures).not.toHaveBeenCalled();
    const slider = el.querySelector<HTMLInputElement>('[aria-label="Exposure (stops) slider"]')!;
    slider.value = '0.8';
    fire(slider, new Event('input', { bubbles: true }));
    // Nothing is laid on the timeline, so nothing waits to be saved.
    expect(effects()).toEqual([LUT]);
    expect(asked()).toEqual({
      version: 'v1',
      times: [5],
      width: 640,
      ops: [{ op: 'updateClip', clipId: 'b', patch: { effects: [LUT, grade({ exposure: 0.8 })] } }],
    });
    await vi.waitFor(() =>
      expect(el.querySelector('img')?.getAttribute('src')).toBe('data:image/jpeg;base64,QUJD')
    );
    fire(slider, new Event('change', { bubbles: true }));
    await vi.waitFor(() => expect(engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    expect(engine.timelinePictures).toHaveBeenCalledTimes(1);
  });

  it('shows the selection without saving it', () => {
    const el = open({ b: [grade({ qualifier: { luma: [0, 0.5] } })] });
    tick(el, 'Show what is selected (not saved)');
    expect(asked().ops[0].patch.effects).toEqual([
      grade({ qualifier: { luma: [0, 0.5] }, matte: true }),
    ]);
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
  });

  it('is not asked for with the playhead off the clip', () => {
    const el = open({ playhead: 1 });
    set(el, 'Warmth', '0.5');
    expect(engine.timelinePictures).not.toHaveBeenCalled();
    expect(el.textContent).toContain('Move the playhead over the clip');
  });
});

describe('stills and tracking', () => {
  it('keeps a still with its grade and puts that grade on another clip', async () => {
    const first = open({ b: [grade({ saturation: 0 })] });
    press(first, 'Keep a still of this frame');
    await vi.waitFor(() => expect(readStills('p1')).toHaveLength(1));
    const el = open({ a: [BLUR], selected: ['a'], playhead: 1 });
    press(el, 'Apply the grade of the still at 0:05.000');
    expect(effects('a')).toEqual([BLUR, grade({ saturation: 0 })]);
    press(el, 'Remove the still at 0:05.000');
    expect(readStills('p1')).toEqual([]);
  });

  it('asks the assistant to track the window, as a change to review', async () => {
    const el = open({ b: [LUT, grade({ mask: { box: [0.1, 0.2, 0.5, 0.6] } })] });
    press(el, 'Track with the assistant');
    await vi.waitFor(() => expect(engine.createTask).toHaveBeenCalled());
    const [projectId, body] = engine.createTask.mock.calls[0]!;
    expect(projectId).toBe('p1');
    expect(body.instruction).toContain('effects index 1 of clip b');
    expect(JSON.stringify(body)).not.toContain('autoApprove');
    expect(engine.proposeChangeSummary).not.toHaveBeenCalled();
  });
});
