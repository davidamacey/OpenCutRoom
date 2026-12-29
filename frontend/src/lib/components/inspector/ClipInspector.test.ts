// @vitest-environment jsdom
import {
  applyOps,
  compoundTimeline,
  KEYABLE_EFFECT_PARAMS,
  Timeline as TimelineSchema,
} from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { PICTURE_DEFS } from '#lib/inspector/effects.js';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { makeOps } from '#lib/timeline/compound.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { adjustment, asset, caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
import { HAND_EDIT } from '#lib/timeline/handEdit.js';
import ClipInspector from './ClipInspector.svelte';

const fake = vi.hoisted(() => ({
  session: null as unknown as Record<string, unknown>,
  engine: {
    proposeChangeSummary: vi.fn(),
    luts: vi.fn(),
    importLut: vi.fn(),
    transitions: vi.fn(),
    transcript: vi.fn(),
    hosts: vi.fn(),
    createTask: vi.fn(),
  },
}));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => withPlace(fake.session) }));
// The editor makes one timeline controller; the timeline and the inspector both use it.
const shared = vi.hoisted(() => ({ timeline: null as unknown }));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => shared.timeline }));
vi.mock('#lib/engine/client.js', () => ({
  engine: fake.engine,
  engineError: (e: Error) => e.message,
}));

const tl = TimelineSchema.parse(
  timeline([
    track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14)]),
    track('a1', 'audio', [media('song', 0, 0, 8, { mediaId: 'm2' })]),
    track('c1', 'caption', [caption('cap', 1, 3, '<b>spoken</b>')]),
  ])
);

/** The test cut with clip `b` carrying `effects`. */
const withEffects = (effects: unknown[]) =>
  TimelineSchema.parse(
    timeline([
      track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14, { effects } as never)]),
    ])
  );

function open(selected: string[], cut = tl, { playhead = 5, media: extra = [] as unknown[] } = {}) {
  fake.session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      head: 'v1',
      settings: { fps: 30, width: 1920, height: 1080 },
      media: [
        { ...asset('m1', 100), name: 'talk.mp4', transcriptId: 't1' },
        asset('m2', 60, 'audio'),
        ...extra,
      ],
    },
    timeline: cut,
    error: null,
    playhead,
    selectedClipIds: selected,
    range: null,
    seek: vi.fn(),
    refresh: vi.fn().mockResolvedValue(undefined),
  };
  shared.timeline = new TimelineController(fake.session as never, fake.engine as never);
  return mountUi(ClipInspector as never);
}

beforeEach(() => {
  fake.engine.proposeChangeSummary.mockReset().mockResolvedValue({ change: { id: 'x' } });
  fake.engine.luts.mockReset().mockResolvedValue({ luts: [{ id: 'l', name: 'Warm', path: 'w' }] });
  fake.engine.transitions.mockReset().mockResolvedValue({ packs: [] });
  fake.engine.transcript.mockReset();
});

function field(el: HTMLElement, label: string): HTMLInputElement | HTMLSelectElement {
  const found = [...el.querySelectorAll('label')].find(
    (l) => l.querySelector('.label')?.textContent === label || l.textContent?.trim() === label
  );
  const input = found?.htmlFor
    ? el.querySelector(`#${CSS_escape(found.htmlFor)}`)
    : found?.querySelector('input, select, textarea');
  return input as HTMLInputElement;
}
const CSS_escape = (id: string) => id.replace(/[^\w-]/g, '\\$&');

function change(input: HTMLElement, value: string | boolean) {
  const node = input as HTMLInputElement;
  if (typeof value === 'boolean') node.checked = value;
  else node.value = value;
  node.dispatchEvent(new Event('change', { bubbles: true }));
  flushSync();
}

function tab(el: HTMLElement, name: string) {
  [...el.querySelectorAll<HTMLButtonElement>('[role="tab"]')]
    .find((t) => t.textContent?.trim() === name)!
    .click();
  flushSync();
}

const saved = (call = 0) => fake.engine.proposeChangeSummary.mock.calls[call]![1];

describe('a compound clip in the inspector', () => {
  const cut = TimelineSchema.parse(
    timeline([track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14)])])
  );
  const { ops, clipId } = makeOps(cut, ['a']);
  const withOne = applyOps(cut, ops);
  const said = (el: HTMLElement) => el.textContent!.replace(/\s+/g, ' ');

  it('is set as one clip, picture and sound, and says why the tools for a recording are missing', async () => {
    const el = open([clipId, 'b'], withOne);
    expect(el.querySelector('option')!.textContent).toContain('v1: Compound clip,');
    expect(said(el)).toContain('Take the compound clip apart to use them');
    expect(said(el)).not.toContain('Subject mask');
    expect(el.querySelector('section[aria-label="Takes"]')).toBeNull();
    change(field(el, 'Speed (times)'), '0.5');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    expect(saved().ops[0]).toMatchObject({ op: 'updateClip', clipId, patch: { speed: 0.5 } });

    tab(el, 'Sound');
    expect(field(el, 'Volume (dB)')).toBeDefined();
    expect(said(el)).toContain('Take the compound clip apart to use them');
    tab(el, 'Transition');
    expect(said(el)).not.toContain('Take the compound clip apart');
  });

  it('says the same tools are for the whole video on a clip inside an opened one', () => {
    const compoundId = withOne.compounds![0].id;
    const el = open(['a'], compoundTimeline(withOne, compoundId));
    expect(said(el)).not.toContain('not inside a compound clip');
    fake.session.opened = [{ id: compoundId, clipId }];
    fake.session.timeline = withOne;
    shared.timeline = new TimelineController(fake.session as never, fake.engine as never);
    const inside = mountUi(ClipInspector as never);
    expect(said(inside)).toContain('not inside a compound clip');
    expect(inside.querySelector('section[aria-label="Takes"]')).toBeNull();
    tab(inside, 'Captions');
    expect(said(inside)).toContain('Go back to the whole video');
    fake.session.selectedClipIds = [];
    const none = mountUi(ClipInspector as never);
    tab(none, 'Sound');
    expect(field(none, 'Level the whole video to a loudness')).toBeUndefined();
    expect(said(none)).toContain('Go back to the whole video');
  });
});

describe('an adjustment clip in the inspector', () => {
  const graded = TimelineSchema.parse(
    timeline([
      track('v1', 'video', [media('a', 0, 0, 4), media('b', 4, 10, 14)]),
      track('v2', 'video', [adjustment('look', 0, 8, { effects: [] })]),
    ])
  );

  it('sets its effects and strength, and offers only what it can carry', async () => {
    const el = open(['look'], graded);
    const offered = [...el.querySelectorAll('[data-effect]')].map((e) =>
      e.getAttribute('data-effect')
    );
    expect(offered).toContain('vignette');
    expect(offered).not.toContain('chromaKey');
    expect(offered).not.toContain('stabilize');
    for (const footage of [
      'Mirror',
      'Rounded corners',
      'Picture fade in (s)',
      'Speed',
      'Match the colour of',
    ])
      expect(field(el, footage)).toBeUndefined();

    change(el.querySelector('[data-effect="vignette"] input')!, true);
    change(field(el, 'Strength (%)'), '40');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(2));
    expect(saved().ops).toEqual([
      {
        op: 'updateClip',
        clipId: 'look',
        patch: { effects: [{ type: 'vignette', params: { amount: 0.5 }, enabled: true }] },
      },
    ]);
    expect(saved(1)).toMatchObject({ autoApprove: true, reason: HAND_EDIT });
    expect(saved(1).ops[0].patch).toEqual({ opacity: 0.4 });
  });

  it('moves, masks and blends what is under it', async () => {
    const el = open(['look'], graded);
    change(field(el, 'Size'), '1.5');
    change(field(el, 'Blend'), 'screen');
    change(field(el, 'Shape'), 'circle');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(3));
    expect(saved().ops[0]).toMatchObject({ clipId: 'look', patch: { transform: { scale: 1.5 } } });
    expect(saved(1).ops[0].patch).toEqual({ blendMode: 'screen' });
    expect(saved(2).ops[0].patch.mask).toMatchObject({ shape: 'circle', radius: 0.5 });
  });

  it('says it has no sound or transition of its own', () => {
    const el = open(['look'], graded);
    tab(el, 'Transition');
    expect(el.textContent).toContain('Select');
    tab(el, 'Sound');
    expect(field(el, 'Volume (dB)')).toBeUndefined();
  });
});

describe('ClipInspector', () => {
  it("saves through the timeline's own controller, so the timeline shows the edit and one save runs at a time", async () => {
    const el = open(['b']);
    const commit = vi.spyOn(shared.timeline as TimelineController, 'commit');
    change(field(el, 'Opacity (%)'), '50');
    await vi.waitFor(() => expect(commit).toHaveBeenCalledTimes(1));
  });

  it('saves a picture change as an approved updateClip on the version it was made on', async () => {
    const el = open(['b']);
    change(field(el, 'Opacity (%)'), '50');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved()).toEqual({
      fromVersion: 'v1',
      autoApprove: true,
      reason: HAND_EDIT,
      description: 'Set opacity',
      ops: [{ op: 'updateClip', clipId: 'b', patch: { opacity: 0.5 } }],
    });
  });

  it('saves quick successive changes one after the other, dropping none', async () => {
    const el = open(['b']);
    change(field(el, 'Opacity (%)'), '50');
    change(field(el, 'Picture fade in (s)'), '1');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(2));
    expect(saved(1).ops[0].patch).toEqual({ videoFadeIn: 1 });
  });

  it('offers the engine’s LUTs and saves the pick as a look', async () => {
    const el = open(['b']);
    await vi.waitFor(() =>
      expect(field(el, 'LUT').querySelector('option[value="w"]')).toBeTruthy()
    );
    change(field(el, 'LUT'), 'w');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch.effects).toEqual([
      { type: 'lut', params: { file: 'w', look: true }, enabled: true },
    ]);
  });

  it('keys out a green screen with the renderer’s defaults', async () => {
    const el = open(['b']);
    change(field(el, 'Key out a colour'), true);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    expect(saved().ops[0].patch.effects).toEqual([
      {
        type: 'chromaKey',
        params: { color: '#00B140', similarity: 0.12, blend: 0.06, spill: 1 },
        enabled: true,
      },
    ]);
  });

  it('keeps a keyed clip’s settings and takes the chosen screen colour', async () => {
    const keyed = {
      type: 'chromaKey',
      params: { color: '#00B140', similarity: 0.3 },
      enabled: true,
    };
    const el = open(['b'], withEffects([keyed]));
    expect((field(el, 'Closeness') as HTMLInputElement).value).toBe('0.3');
    change(field(el, 'Screen colour'), '#0047bb');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch.effects).toEqual([
      { type: 'chromaKey', params: { color: '#0047BB', similarity: 0.3 }, enabled: true },
    ]);
  });

  it('steadies the picture only at the radii the renderer takes', async () => {
    const el = open(['b']);
    change(field(el, 'Steady the picture'), true);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    expect(saved().ops[0].patch.effects).toEqual([
      { type: 'stabilize', params: { radius: 16 }, enabled: true },
    ]);
    const steady = open(
      ['b'],
      withEffects([{ type: 'stabilize', params: { radius: 32 }, enabled: true }])
    );
    const radius = field(steady, 'Shake to follow (px)') as HTMLInputElement;
    expect([radius.value, radius.min, radius.max, radius.step]).toEqual(['32', '16', '64', '16']);
  });

  it('edits the sound clip of a selection on the Sound tab', async () => {
    const el = open(['a', 'song']);
    tab(el, 'Sound');
    change(field(el, 'Mute'), true);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops).toEqual([{ op: 'updateClip', clipId: 'song', patch: { volume: 0 } }]);
  });

  it('asks the engine to duck music under the speech of the other recordings', async () => {
    const el = open(['song']);
    tab(el, 'Sound');
    [...el.querySelectorAll('button')]
      .find((b) => b.textContent?.trim() === 'Duck under speech')!
      .click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    // The engine reads the transcripts and makes the level keys; the page sends only the step.
    expect(fake.engine.transcript).not.toHaveBeenCalled();
    expect(saved().description).toBe('Duck under speech');
    expect(saved().ops).toEqual([{ op: 'duckUnderSpeech', clipId: 'song', depthDb: -18 }]);
  });

  it('splits the sound at the cut into a clip as an engine step', async () => {
    const el = open(['b']);
    tab(el, 'Transition');
    change(field(el, 'Which sound moves'), 'trails');
    change(field(el, 'By (s)'), '1.5');
    [...el.querySelectorAll('button')]
      .find((b) => b.textContent?.trim() === 'Split the sound')!
      .click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops).toEqual([
      { op: 'splitJoin', leftClipId: 'a', rightClipId: 'b', trails: 1.5 },
    ]);
    expect(saved().description).toBe('L cut');
  });

  it('puts a transition on from the built-in list', async () => {
    const el = open(['b']);
    tab(el, 'Transition');
    change(field(el, 'Into this clip'), 'dissolve');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch.transitionIn).toMatchObject({ type: 'dissolve', duration: 0.5 });
  });

  it('shows caption words as text and styles the whole video with no caption chosen', async () => {
    const el = open(['cap']);
    tab(el, 'Captions');
    expect(el.querySelector('textarea')?.value).toBe('<b>spoken</b>');
    expect(el.querySelector('[role="tabpanel"] b')).toBeNull();
    change(field(el, 'Font'), 'Lora');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops).toEqual([
      { op: 'setTimeline', patch: { captionStyle: { fontFamily: 'Lora' } } },
    ]);
  });

  it('shows and saves caption colour opacity as a percentage', async () => {
    const styled = TimelineSchema.parse({
      ...tl,
      captionStyle: { backgroundColor: '#00000099' },
    });
    const el = open(['cap'], styled);
    tab(el, 'Captions');
    const opacity = field(el, 'Background opacity (%)');
    expect(opacity.value).toBe('60');
    change(opacity, '50');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops).toEqual([
      { op: 'setTimeline', patch: { captionStyle: { backgroundColor: '#00000080' } } },
    ]);
  });

  it('names caption styles in words, keeping their ids as the values', () => {
    const el = open(['cap']);
    tab(el, 'Captions');
    const options = [...(field(el, 'Animation') as HTMLSelectElement).options];
    expect(options.map((o) => o.textContent)).toContain('None');
    expect(options.map((o) => o.value)).toContain('none');
    for (const o of options) expect(o.textContent).toMatch(/^[A-Z]/);
  });

  it('keeps the whole video’s loudness reachable with nothing selected', async () => {
    const el = open([]);
    expect(el.textContent).toContain('Select a picture clip');
    tab(el, 'Sound');
    change(field(el, 'Level the whole video to a loudness'), true);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0]).toMatchObject({
      op: 'setTimeline',
      patch: { audioEffects: [{ type: 'loudnorm', params: { i: -14 } }] },
    });
  });

  const press = (el: HTMLElement, name: string) =>
    [...el.querySelectorAll('button')]
      .find((b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name)!
      .click();
  const keyed = () =>
    TimelineSchema.parse(
      timeline([
        track('v1', 'video', [
          media('b', 4, 10, 14, {
            opacityKeyframes: [{ time: 0, opacity: 0.5, ease: 'linear' }],
          }),
        ]),
      ])
    );

  it('adds an opacity key at the playhead', async () => {
    const el = open(['b']);
    press(el, 'Add an opacity key here');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch).toEqual({
      opacityKeyframes: [{ time: 1, opacity: 1, ease: 'linear' }],
    });
  });

  it('moves an opacity key to the playhead and shows the opacity there', async () => {
    const el = open(['b'], keyed());
    expect(el.textContent).toContain('Shown at 50% here');
    press(el, 'Move the key at 0:00.000 to the playhead');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch).toEqual({
      opacityKeyframes: [{ time: 1, opacity: 0.5, ease: 'linear' }],
    });
  });

  const graded = (keys: [number, number][] = []) =>
    withEffects([
      {
        type: 'color',
        params: { saturation: 1 },
        enabled: true,
        ...(keys.length && {
          keyframes: {
            saturation: keys.map(([time, value]) => ({ time, value, ease: 'linear' })),
          },
        }),
      },
    ]);
  const button = (el: Element, name: string) =>
    el.querySelector<HTMLButtonElement>(`button[aria-label="${name}"]`);
  const sent = async () => {
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    return saved().ops[0].patch.effects[0];
  };

  it('keys a colour setting at the playhead', async () => {
    const el = open(['b'], graded());
    const diamond = button(el, 'Add a colour correction saturation key here')!;
    expect(diamond.getAttribute('aria-pressed')).toBe('false');
    diamond.click();
    expect((await sent()).keyframes).toEqual({
      saturation: [{ time: 1, value: 1, ease: 'linear' }],
    });
  });

  it('shows the value at the playhead and writes a change of it as a key', async () => {
    const el = open(
      ['b'],
      graded([
        [0, 0],
        [2, 1],
      ])
    );
    const value = field(el, 'Saturation') as HTMLInputElement;
    expect(value.value).toBe('0.5');
    change(value, '2');
    const effect = await sent();
    expect(effect.params).toEqual({ saturation: 1 });
    expect(
      effect.keyframes.saturation.map((k: { time: number; value: number }) => [k.time, k.value])
    ).toEqual([
      [0, 0],
      [1, 2],
      [2, 1],
    ]);
  });

  it('takes the key at the playhead off with the same diamond', async () => {
    const el = open(['b'], graded([[1, 0]]));
    const diamond = button(el, 'Remove the colour correction saturation key here')!;
    expect(diamond.getAttribute('aria-pressed')).toBe('true');
    diamond.click();
    expect((await sent()).keyframes).toBeUndefined();
  });

  it('goes to the previous and next key', () => {
    const el = open(
      ['b'],
      graded([
        [0, 0],
        [1, 1],
        [3, 0],
      ])
    );
    button(el, 'Previous colour correction saturation key')!.click();
    button(el, 'Next colour correction saturation key')!.click();
    // The clip starts 4 s into the cut.
    expect(vi.mocked(fake.session.seek as (t: number) => void).mock.calls).toEqual([[4], [7]]);
    const none = open(['b'], graded());
    expect(button(none, 'Previous colour correction saturation key')!.disabled).toBe(true);
    expect(button(none, 'Next colour correction saturation key')!.disabled).toBe(true);
  });

  it('lists the keys with their curve and moves one to the playhead', async () => {
    const el = open(['b'], graded([[0, 0]]));
    const list = el.querySelector('ul[aria-label="Colour correction Saturation keys"]')!;
    const curve = list.querySelector<HTMLSelectElement>('select')!;
    expect(curve.value).toBe('linear');
    change(curve, 'easeIn');
    expect((await sent()).keyframes.saturation).toEqual([{ time: 0, value: 0, ease: 'easeIn' }]);
    press(list as HTMLElement, 'Move the key at 0:00.000 to the playhead');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(2));
    expect(saved(1).ops[0].patch.effects[0].keyframes.saturation[0].time).toBe(1);
  });

  it('gives a key button to the settings the engine can key, and to no other', () => {
    const el = open(
      ['b'],
      withEffects([
        ...['color', 'vignette', 'blur', 'saturation', 'brightness', 'contrast'].map((type) => ({
          type,
          params: {},
          enabled: true,
        })),
      ])
    );
    for (const def of PICTURE_DEFS) {
      const shown = el.querySelector(`[data-effect="${def.type}"]`);
      if (!shown) continue;
      expect(shown.querySelectorAll('button[aria-pressed]').length, def.type).toBe(
        def.params.filter((p) => KEYABLE_EFFECT_PARAMS[def.type]?.includes(p.key)).length
      );
    }
    // Every setting in the engine's table has a control to key it.
    for (const [type, params] of Object.entries(KEYABLE_EFFECT_PARAMS)) {
      const keys = PICTURE_DEFS.find((d) => d.type === type)?.params.map((p) => p.key);
      expect(keys, type).toEqual(expect.arrayContaining([...params]));
    }
  });

  it('offers a lone saturation, brightness or contrast effect only on a clip that has one', () => {
    expect(open(['b']).querySelector('[data-effect="saturation"]')).toBeNull();
    const el = open(['b'], withEffects([{ type: 'saturation', params: { value: 0.5 } }]));
    const lone = el.querySelector<HTMLElement>('[data-effect="saturation"]')!;
    expect((field(lone, 'Level') as HTMLInputElement).value).toBe('0.5');
  });

  it('can’t key or change a keyed setting while the playhead is off the clip', () => {
    const el = open(
      ['a'],
      TimelineSchema.parse(
        timeline([
          track('v1', 'video', [
            media('a', 0, 0, 4, {
              effects: [
                {
                  type: 'vignette',
                  params: {},
                  enabled: true,
                  keyframes: { amount: [{ time: 1, value: 0.9, ease: 'linear' }] },
                },
              ],
            } as never),
          ]),
        ])
      )
    );
    expect(button(el, 'Add a vignette amount key here')!.disabled).toBe(true);
    expect((field(el, 'Amount') as HTMLInputElement).disabled).toBe(true);
    expect(button(el, 'Previous vignette amount key')!.disabled).toBe(false);
  });

  it('names blend modes and curves in words, keeping their ids as the values', () => {
    const el = open(['b'], keyed());
    const options = (select: Element) =>
      [...select.querySelectorAll('option')].map((o) => [o.value, o.textContent]);
    expect(options(field(el, 'Blend'))).toContainEqual(['screen', 'Screen']);
    const curve = el.querySelector('select[aria-label="Curve after 0:00.000"]')!;
    expect(options(curve)).toContainEqual(['easeInOut', 'Ease in out']);
    expect(options(curve)).toContainEqual(['expoIn', 'Exponential in']);
  });

  it('shapes a key’s curve with bezier handles, and lists a key trimmed off the start', async () => {
    const el = open(
      ['b'],
      withEffects([
        {
          type: 'vignette',
          params: {},
          enabled: true,
          keyframes: { amount: [{ time: -1, value: 0.9, ease: 'linear' }] },
        },
      ])
    );
    const list = el.querySelector<HTMLElement>('ul[aria-label="Vignette Amount keys"]')!;
    expect(list.textContent).toContain('-0:01.000');
    change(list.querySelector('select')!, 'custom');
    expect((await sent()).keyframes.amount[0].ease).toEqual([0.25, 0.25, 0.75, 0.75]);
  });

  it('draws a bezier key’s curve and moves a handle with the arrow keys', async () => {
    const el = open(
      ['b'],
      withEffects([
        {
          type: 'vignette',
          params: {},
          enabled: true,
          keyframes: { amount: [{ time: 0, value: 0.9, ease: [0.5, 0, 0.5, 1] }] },
        },
      ])
    );
    const list = el.querySelector<HTMLElement>('ul[aria-label="Vignette Amount keys"]')!;
    expect(list.querySelector('select')!.value).toBe('custom');
    button(list, 'Shape the curve after 0:00.000')!.click();
    flushSync();
    const handle = list.querySelector('[data-handle="0"]')!;
    handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    handle.dispatchEvent(new KeyboardEvent('keyup', { key: 'ArrowUp', bubbles: true }));
    expect((await sent()).keyframes.amount[0].ease).toEqual([0.5, 0.05, 0.5, 1]);
  });

  it('keys the crop of a moving clip, and its mask', async () => {
    const moving = TimelineSchema.parse(
      timeline([
        track('v1', 'video', [
          media('b', 4, 10, 14, {
            mask: { shape: 'circle', radius: 0.5 },
            keyframes: [{ time: 0, transform: { x: 0 } }],
          } as never),
        ]),
      ])
    );
    const el = open(['b'], moving);
    press(el, 'Key the crop here');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch.keyframes[1]).toMatchObject({
      time: 1,
      transform: { cropLeft: 0, cropBottom: 0 },
    });
    press(el, 'Add a mask key here');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(2));
    expect(saved(1).ops[0].patch.keyframes.at(-1).mask).toMatchObject({ radius: 0.5 });
  });

  it('adds an equaliser band to a clip’s sound', async () => {
    const el = open(['song']);
    tab(el, 'Sound');
    change(field(el, 'Equaliser'), true);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    const eq = { type: 'eq', params: { highpass: 80, lowpass: 12000 }, enabled: true };
    expect(saved().ops[0].patch.effects).toEqual([eq]);
    const banded = open(['b'], withEffects([eq]));
    tab(banded, 'Sound');
    press(banded, 'Add a band');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(2));
    expect(saved(1).ops[0].patch.effects[0].params).toEqual({
      highpass: 80,
      lowpass: 12000,
      bands: [{ frequency: 1000, gain: 0, width: 1 }],
    });
  });

  it('sets the true peak of the whole video’s loudness', async () => {
    const cut = TimelineSchema.parse({
      ...tl,
      audioEffects: [{ type: 'loudnorm', params: { i: -16 }, enabled: true }],
    });
    const el = open([], cut);
    tab(el, 'Sound');
    change(field(el, 'True peak (dBTP)'), '-2');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch.audioEffects).toEqual([
      { type: 'loudnorm', params: { i: -16, tp: -2 }, enabled: true },
    ]);
  });

  it('says so when the library cannot be read', async () => {
    fake.engine.luts.mockRejectedValue(new Error('Engine down.'));
    const el = open(['b']);
    await vi.waitFor(() =>
      expect(el.querySelector('[role="alert"]')?.textContent).toContain('Engine down.')
    );
  });
});

describe('ClipInspector speed, reverse and freeze on a picture and its sound', () => {
  // A picture and its sound on two tracks, in sync, and the pair after them.
  const shot = (linked: boolean) => {
    const link = (id: string) => (linked ? { link: id } : {});
    return TimelineSchema.parse(
      timeline([
        track('v1', 'video', [
          media('v', 0, 0, 4, link('one')),
          media('v2', 4, 10, 12, link('two')),
        ]),
        track('a1', 'audio', [
          media('s', 0, 0, 4, link('one')),
          media('s2', 4, 10, 12, link('two')),
        ]),
      ])
    );
  };

  const edits: [string, string | boolean, Record<string, unknown>][] = [
    ['Speed (times)', '2', { speed: 2 }],
    ['Play backwards', true, { reverse: true }],
    ['Hold the first frame', true, { freezeFrame: true }],
  ];

  /** The clips the first save changed, with what it set on each. */
  async function retimed(
    linked: boolean,
    selected: string[],
    label: string,
    value: string | boolean
  ) {
    const el = open(selected, shot(linked));
    change(field(el, label), value);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    const ops = saved().ops as { op: string; clipId: string; patch: unknown }[];
    return ops.filter((o) => o.op === 'updateClip').map((o) => [o.clipId, o.patch]);
  }

  it.each(edits)('%s changes a linked pair selected together', async (label, value, patch) => {
    // What a click selects with Linked selection on.
    expect(await retimed(true, ['v', 's'], label, value)).toEqual([
      ['v', patch],
      ['s', patch],
    ]);
  });

  it.each(edits)('%s leaves the linked sound not selected', async (label, value, patch) => {
    // Alt-click, or a click with Linked selection off.
    expect(await retimed(true, ['v'], label, value)).toEqual([['v', patch]]);
  });

  it.each(edits)(
    '%s leaves sound that was unlinked, though in sync',
    async (label, value, patch) => {
      expect(await retimed(false, ['v'], label, value)).toEqual([['v', patch]]);
    }
  );
});

describe('ClipInspector speed, reverse and freeze on several clips selected', () => {
  // A picture with its sound, an unrelated picture, a still and unrelated music.
  const cut = TimelineSchema.parse(
    timeline([
      track('v1', 'video', [
        media('v', 0, 0, 4, { link: 'one' }),
        media('other', 4, 10, 14),
        media('still', 8, 0, 4, { mediaId: 'photo' }),
      ]),
      track('a1', 'audio', [media('s', 0, 0, 4, { link: 'one' })]),
      track('a2', 'audio', [media('song', 0, 0, 8, { mediaId: 'm2' })]),
    ])
  );
  const selected = ['v', 's', 'other', 'still', 'song'];
  const several = (playhead?: number) =>
    open(selected, cut, { playhead, media: [asset('photo', 4, 'image')] });
  const changed = () =>
    (saved().ops as { op: string; clipId: string; patch: Record<string, unknown> }[])
      .filter((o) => o.op === 'updateClip' && !('link' in o.patch))
      .map((o) => [o.clipId, o.patch]);

  it.each([
    ['Speed (times)', '2', { speed: 2 }],
    ['Play backwards', true, { reverse: true }],
    ['Hold the first frame', true, { freezeFrame: true }],
  ] as const)('%s changes every one in one save, but not a still', async (label, value, patch) => {
    change(field(several(), label), value);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(changed()).toEqual([
      ['v', patch],
      ['other', patch],
      ['s', patch],
      ['song', patch],
    ]);
    expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1);
  });

  it('adds a speed key to the clip edited and its linked sound only', async () => {
    const el = several(1);
    const add = [...el.querySelectorAll('button')].find(
      (b) => b.textContent?.trim() === 'Add a speed key here'
    )!;
    add.click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(changed().map(([id]) => id)).toEqual(['v', 's']);
  });

  it('says which settings change all of them', () => {
    expect(several().textContent).toContain(
      'Speed, reverse and freeze change all the clips selected; ramps change the clip edited.'
    );
  });
});

describe('smooth slow motion', () => {
  const cut = (extra: object) =>
    TimelineSchema.parse(
      timeline([
        track('v1', 'video', [media('slow', 0, 0, 4, extra as never)]),
        track('a1', 'audio', [media('sound', 0, 0, 4, { speed: 0.5 })]),
      ])
    );
  const offer = (el: HTMLElement) =>
    [...el.querySelectorAll('button')].find((b) => b.textContent?.includes('slow motion smooth'));

  it('is offered for a video that plays slower than its file, flat or in a ramp', () => {
    const ramp = [
      { time: 0, speed: 1 },
      { time: 2, speed: 0.4 },
    ];
    expect(offer(open(['slow'], cut({ speed: 0.25 })))).toBeDefined();
    expect(offer(open(['slow'], cut({ speedKeyframes: ramp })))).toBeDefined();
    expect(offer(open(['slow'], cut({ speed: 1 })))).toBeUndefined();
    expect(offer(open(['slow'], cut({ speed: 0.25, freezeFrame: true })))).toBeUndefined();
  });

  it('starts the job for the clip and says the change waits for review', async () => {
    const job = { id: 'j', state: 'succeeded', progress: 1, result: { change_id: 'c' } };
    const fetched = vi.fn(async (path: string, _init?: RequestInit) =>
      path.endsWith('/smooth-motion')
        ? new Response(JSON.stringify({ job }), { status: 202 })
        : new Response(JSON.stringify({ items: [], next_cursor: null }))
    );
    vi.stubGlobal('fetch', fetched);
    const el = open(['slow'], cut({ speed: 0.25 }));
    offer(el)!.click();
    await vi.waitFor(() => {
      flushSync();
      expect(el.textContent).toContain('The smooth copy waits in Review.');
    });
    const [path, init] = fetched.mock.calls.find(([p]) => p.includes('smooth'))!;
    expect(path).toMatch(/\/api\/projects\/p1\/smooth-motion$/);
    expect(JSON.parse(String(init?.body))).toEqual({ clip_id: 'slow' });
    vi.unstubAllGlobals();
  });
});

describe('the 360° view in the inspector', () => {
  const tagged = (extra: object = {}) => ({
    ...asset('sphere', 30),
    width: 640,
    height: 320,
    projection: 'equirectangular',
    ...extra,
  });
  const cut = (extra: object = {}) =>
    TimelineSchema.parse(
      timeline([track('v1', 'video', [media('a', 0, 0, 8, { mediaId: 'sphere', ...extra })])])
    );
  const show = (extra: object = {}, clip: object = {}, playhead = 2) =>
    open(['a'], cut(clip), { playhead, media: [tagged(extra)] });
  const button = (el: HTMLElement, name: string) =>
    [...el.querySelectorAll('button')].find(
      (b) => (b.getAttribute('aria-label') ?? b.textContent?.trim()) === name
    )!;
  const view = { yaw: 0, pitch: 0, roll: 0, fov: 90 };

  it('turns the view, saved as one step', async () => {
    const el = show();
    change(field(el, 'Left and right (degrees)'), '-90');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    expect(saved().ops).toEqual([
      { op: 'updateClip', clipId: 'a', patch: { sphericalCamera: { ...view, yaw: -90 } } },
    ]);
  });

  it('keys the view at the playhead and lists the key', async () => {
    const el = show();
    button(el, 'Add a view key here').click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(1));
    expect(saved().ops[0].patch.sphericalCamera.keyframes).toEqual([
      { ...view, time: 2, ease: 'linear' },
    ]);
  });

  it('shows the engine’s value between keys, and waits for the playhead off the clip', () => {
    const keyframes = [
      { ...view, yaw: 170, time: 0 },
      { ...view, yaw: -150, time: 4 },
    ];
    const moving = { sphericalCamera: { ...view, keyframes } };
    const on = show({}, moving);
    expect(field(on, 'Left and right (degrees)').value).toBe('-170');
    expect(on.querySelectorAll('[aria-label="360° view keys"] li')).toHaveLength(2);
    const off = show({}, moving, 20);
    expect(field(off, 'Left and right (degrees)').disabled).toBe(true);
    expect(field(off, 'Left and right (degrees)').value).toBe('-150');
    expect(button(off, 'Add a view key here').disabled).toBe(true);
  });

  it('is offered for an older 2:1 MP4, and not for other footage', () => {
    const older = show({ projection: undefined });
    expect(older.textContent).toContain('360° view');
    expect(older.textContent).toContain('not marked as 360°');
    const flat = show({ projection: undefined, height: 360 });
    expect(flat.textContent).not.toContain('360°');
  });
});
