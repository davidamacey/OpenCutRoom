// @vitest-environment jsdom
// The title form: what is drawn, where it lands, and what is said when it cannot be.
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import { titlePage } from '#lib/titles/page.js';
import { DEFAULT_LOOK, templateById } from '#lib/titles/templates.js';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import TitleDialog from './TitleDialog.svelte';

const fake = vi.hoisted(() => ({
  session: null as unknown as Record<string, unknown>,
  controller: { ensureTimeline: vi.fn(), commit: vi.fn(), select: vi.fn() },
  engine: {
    styleGuides: vi.fn(),
    graphic: vi.fn(),
    startGraphicRender: vi.fn(),
    waitGraphicRender: vi.fn(),
  },
}));
vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => withPlace(fake.session) }));
vi.mock('#lib/editor/shared.js', () => ({ timelineController: () => fake.controller }));
vi.mock('#lib/engine/client.js', () => ({
  engine: fake.engine,
  engineError: (e: Error) => e.message,
}));

const cut = timeline([
  track('v1', 'video', [media('a', 0, 0, 10)]),
  track('v2', 'video', [media('t', 1, 0, 4, { mediaId: 'g1' }), media('n', 7, 0, 2)]),
]);

const drawn = (extra: object = {}) => ({
  missingFonts: [],
  problems: [],
  checks: [],
  media: { id: 'm9', duration: 4 },
  ...extra,
});

const onclose = vi.fn();
function open(props: { clipId?: string } = {}) {
  dialog = mountUi(TitleDialog as never, { onclose, ...props });
}
let dialog: HTMLElement;

const labelled = <T extends Element = HTMLInputElement>(label: string): T => {
  const found = [...dialog.querySelectorAll('label')].find(
    (l) => l.querySelector('.label')?.textContent?.trim() === label
  );
  const control = found?.querySelector('input, textarea, select');
  if (!control) throw new Error(`no field ${label}`);
  return control as unknown as T;
};
const button = (name: string) =>
  [...dialog.querySelectorAll('button')].find((b) => b.textContent?.trim() === name);
function type(label: string, value: string) {
  const input = labelled(label);
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}
const press = (name: string) => {
  button(name)!.click();
  flushSync();
};
const sent = (call = 0) => {
  const [, form, , previewOnly] = fake.engine.startGraphicRender.mock.calls[call];
  return {
    options: JSON.parse(form.get('options')),
    html: form.get('html') as string,
    previewOnly,
  };
};

beforeEach(() => {
  vi.clearAllMocks();
  HTMLDialogElement.prototype.showModal = vi.fn();
  HTMLDialogElement.prototype.close = vi.fn();
  fake.session = {
    projectId: 'p1',
    project: {
      id: 'p1',
      settings: { fps: 30, width: 1920, height: 1080 },
      media: [{ id: 'g1', kind: 'graphic', name: 'Title: Old' }],
    },
    timeline: cut,
    playhead: 2,
    refresh: vi.fn().mockResolvedValue(undefined),
  };
  fake.controller.ensureTimeline.mockResolvedValue(cut);
  fake.controller.commit.mockResolvedValue(true);
  fake.engine.styleGuides.mockResolvedValue({ styleGuides: [] });
  fake.engine.startGraphicRender.mockResolvedValue(drawn());
});

describe('adding a title', () => {
  it('waits for words, then draws it and lays it over the picture', async () => {
    open();
    expect(button('Add to timeline')!.disabled).toBe(true);
    type('Title', 'Hello');
    press('Add to timeline');
    await vi.waitFor(() => expect(onclose).toHaveBeenCalled());

    expect(sent().previewOnly).toBe(false);
    expect(sent().options).toEqual({ name: 'Title: Hello', duration: 4 });
    expect(fake.session.refresh).toHaveBeenCalled();
    const [ops, said] = fake.controller.commit.mock.calls[0];
    expect(ops.map((o: { op: string }) => o.op)).toEqual(['addTrack', 'overwriteClip']);
    expect(ops[1].clip).toMatchObject({ mediaId: 'm9', timelineIn: 2, sourceOut: 4 });
    expect(said).toBe('Add title');
    expect(fake.controller.select).toHaveBeenCalledWith(ops[1].clip.id);
  });

  it('shows a preview drawn over the picture at the playhead, adding nothing', async () => {
    fake.engine.startGraphicRender.mockResolvedValue(
      drawn({ media: undefined, checks: [{ time: 2, jpeg: 'QUJD' }], problems: ['Too small'] })
    );
    open();
    type('Title', 'Hello');
    press('Preview');
    await vi.waitFor(() => expect(dialog.querySelector('img[alt="Title preview"]')).not.toBeNull());
    expect(dialog.querySelector('img')!.getAttribute('src')).toBe('data:image/jpeg;base64,QUJD');
    expect(dialog.textContent).toContain('Too small');
    expect(sent().previewOnly).toBe(true);
    expect(sent().options).toMatchObject({ pictures: true, checkTimes: [2], checkAt: 2 });
    expect(fake.controller.commit).not.toHaveBeenCalled();
  });

  it('names a missing font with the installed ones, and takes one', async () => {
    fake.engine.startGraphicRender.mockResolvedValueOnce(
      drawn({
        media: undefined,
        missingFonts: [{ family: 'Bodoni', sample: 'Hello' }],
        installedFonts: ['Arial', 'Liberation Serif'],
      })
    );
    open();
    type('Title', 'Hello');
    const font = labelled<HTMLSelectElement>('Font');
    font.value = 'other';
    font.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    type('Font name', 'Bodoni');
    press('Add to timeline');
    await vi.waitFor(() => expect(dialog.querySelector('[role="alert"]')).not.toBeNull());
    expect(dialog.querySelector('[role="alert"]')!.textContent).toContain('Bodoni');
    expect(fake.controller.commit).not.toHaveBeenCalled();

    press('Use Liberation Serif');
    press('Add to timeline');
    await vi.waitFor(() => expect(onclose).toHaveBeenCalled());
    expect(sent(1).html).toContain('"Liberation Serif",sans-serif');
  });

  it('offers the designs saved in a style, and works without them', async () => {
    fake.engine.styleGuides.mockRejectedValue(new Error('engine is busy'));
    open();
    await vi.waitFor(() => expect(dialog.textContent).toContain('engine is busy'));
    expect(labelled<HTMLSelectElement>('Template').options).toHaveLength(6);
  });
});

describe('changing a placed title', () => {
  const html = titlePage(templateById('title')!, { title: 'Old' }, DEFAULT_LOOK, 4);

  it('fills the form from the graphic and draws it again into the same clip', async () => {
    fake.engine.graphic.mockResolvedValue({ html });
    open({ clipId: 't' });
    await vi.waitFor(() => expect(labelled('Title').value).toBe('Old'));
    expect(fake.engine.graphic).toHaveBeenCalledWith('p1', 'g1');
    type('Title', 'New');
    press('Update title');
    await vi.waitFor(() => expect(onclose).toHaveBeenCalled());
    expect(sent().options).toEqual({ name: 'Title: New', duration: 4, basedOn: 'g1' });
    expect(fake.controller.commit.mock.calls[0]).toEqual([
      [
        {
          op: 'updateClip',
          clipId: 't',
          patch: { mediaId: 'm9', sourceIn: 0, sourceOut: 4, speed: 1 },
        },
      ],
      'Change title',
    ]);
  });

  it('draws nothing when the new length would run into the next clip', async () => {
    fake.engine.graphic.mockResolvedValue({ html });
    open({ clipId: 't' });
    await vi.waitFor(() => expect(labelled('Title').value).toBe('Old'));
    type('Seconds', '8');
    press('Update title');
    await vi.waitFor(() =>
      expect(dialog.querySelector('[role="alert"]')!.textContent).toContain('6 s')
    );
    expect(fake.engine.startGraphicRender).not.toHaveBeenCalled();
  });

  it('says so when a graphic has no words to change', async () => {
    fake.engine.graphic.mockResolvedValue({ html: '<div>fixed</div>' });
    open({ clipId: 't' });
    await vi.waitFor(() => expect(dialog.textContent).toContain('no words to fill in'));
    expect(button('Update title')).toBeUndefined();
  });
});
