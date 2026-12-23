// @vitest-environment jsdom
import { Timeline as TimelineSchema } from '@scarlet/timeline';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { asset, caption, media, timeline, track } from '#lib/timeline/testFixtures.js';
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
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => fake.session }));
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

function open(selected: string[]) {
  fake.session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      head: 'v1',
      settings: { fps: 30, width: 1920, height: 1080 },
      media: [
        { ...asset('m1', 100), name: 'talk.mp4', transcriptId: 't1' },
        asset('m2', 60, 'audio'),
      ],
    },
    timeline: tl,
    error: null,
    playhead: 5,
    selectedClipIds: selected,
    range: null,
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

describe('ClipInspector', () => {
  it("saves through the timeline's own controller, so the timeline shows the edit and one save runs at a time", async () => {
    const el = open(['b']);
    const commit = vi.spyOn(shared.timeline as TimelineController, 'commit');
    change(field(el, 'Opacity'), '0.5');
    await vi.waitFor(() => expect(commit).toHaveBeenCalledTimes(1));
  });

  it('saves a picture change as an approved updateClip on the version it was made on', async () => {
    const el = open(['b']);
    change(field(el, 'Opacity'), '0.5');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved()).toEqual({
      fromVersion: 'v1',
      autoApprove: true,
      description: 'Set opacity',
      ops: [{ op: 'updateClip', clipId: 'b', patch: { opacity: 0.5 } }],
    });
  });

  it('saves quick successive changes one after the other, dropping none', async () => {
    const el = open(['b']);
    change(field(el, 'Opacity'), '0.5');
    change(field(el, 'Picture fade in (s)'), '1');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalledTimes(2));
    expect(saved(1).ops[0].patch).toEqual({ videoFadeIn: 1 });
  });

  it('offers the engine’s LUTs and saves the pick as a look', async () => {
    const el = open(['b']);
    await vi.waitFor(() => expect(el.textContent).toContain('Warm'));
    change(field(el, 'LUT'), 'w');
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops[0].patch.effects).toEqual([
      { type: 'lut', params: { file: 'w', look: true }, enabled: true },
    ]);
  });

  it('edits the sound clip of a selection on the Sound tab', async () => {
    const el = open(['a', 'song']);
    tab(el, 'Sound');
    change(field(el, 'Mute'), true);
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(saved().ops).toEqual([{ op: 'updateClip', clipId: 'song', patch: { volume: 0 } }]);
  });

  it('ducks music under the speech of the other recordings', async () => {
    fake.engine.transcript.mockResolvedValue({
      id: 't1',
      mediaId: 'm1',
      segments: [
        { id: 's', start: 1, end: 2, text: 'hi', words: [{ text: 'hi', start: 1, end: 2 }] },
      ],
    });
    const el = open(['song']);
    tab(el, 'Sound');
    [...el.querySelectorAll('button')]
      .find((b) => b.textContent?.trim() === 'Duck under speech')!
      .click();
    await vi.waitFor(() => expect(fake.engine.proposeChangeSummary).toHaveBeenCalled());
    expect(fake.engine.transcript).toHaveBeenCalledWith('m1', { granularity: 'word' });
    expect(saved().description).toBe('Duck under speech');
    expect(saved().ops[0].patch.volumeKeyframes).toHaveLength(4);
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

  it('says so when the library cannot be read', async () => {
    fake.engine.luts.mockRejectedValue(new Error('Engine down.'));
    const el = open(['b']);
    await vi.waitFor(() =>
      expect(el.querySelector('[role="alert"]')?.textContent).toContain('Engine down.')
    );
  });
});
