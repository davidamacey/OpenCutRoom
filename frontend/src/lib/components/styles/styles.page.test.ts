// @vitest-environment jsdom
// The Styles page's parts: deleting a study asks first, a failed video says why, a run says where frames go.
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import ProjectStyle from './ProjectStyle.svelte';
import StudyList from './StudyList.svelte';

const engine = vi.hoisted(() => ({
  learnSessions: vi.fn(),
  learnSession: vi.fn(),
  deleteLearnSession: vi.fn(),
  hosts: vi.fn(),
  learnVideoPosterUrl: () => '',
  projects: vi.fn(),
  project: vi.fn(),
  saveStyleGuide: vi.fn(),
}));
vi.mock('#lib/engine/client.js', () => ({ engine, engineError: (e: Error) => e.message }));
vi.mock('#lib/api/http.js', () => ({ apiGet: vi.fn().mockResolvedValue({ default_model: {} }) }));

const study = {
  id: 'ln_1',
  name: 'daylight',
  updatedAt: '2026-01-01T00:00:00Z',
  videos: [{ id: 'v1', name: 'ref.mp4', status: 'failed', error: 'No picture in this file.' }],
  styleDraft: { transitions: [], graphics: [], sounds: [], description: '', instructions: '' },
  skillDraft: { description: '', instructions: '' },
};

let page: HTMLElement;
const button = (name: string) =>
  [...page.querySelectorAll('button')].find(
    (b) => b.getAttribute('aria-label') === name || b.textContent?.trim().startsWith(name)
  )!;
const settle = () => new Promise((r) => setTimeout(r)).then(() => flushSync());
const press = async (name: string) => {
  button(name).click();
  await settle();
};

beforeEach(async () => {
  vi.clearAllMocks();
  HTMLDialogElement.prototype.showModal = vi.fn();
  HTMLDialogElement.prototype.close = vi.fn();
  engine.learnSessions.mockResolvedValue({ learnSessions: [study] });
  engine.learnSession.mockResolvedValue({ learnSession: study, edits: [] });
  engine.deleteLearnSession.mockResolvedValue({});
  engine.hosts.mockResolvedValue({ hosts: [] });
  page = mountUi(StudyList as never, { onsaved: vi.fn() });
  await settle();
});

describe('studies', () => {
  it('deletes only after a yes', async () => {
    await press('Delete daylight');
    expect(engine.deleteLearnSession).not.toHaveBeenCalled();
    await press('Cancel');
    expect(engine.deleteLearnSession).not.toHaveBeenCalled();
    await press('Delete daylight');
    const confirm = [...page.querySelectorAll('button.btn-danger')].at(-1) as HTMLButtonElement;
    confirm.click();
    await settle();
    expect(engine.deleteLearnSession).toHaveBeenCalledWith('ln_1');
  });

  it('says why a video failed, and that frames go to the model before a run', async () => {
    await press('daylight');
    expect(page.textContent).toContain('No picture in this file.');
    expect(page.textContent).toContain('sent to the chosen model');
    expect(button('Study these videos').disabled).toBe(true);
  });
});

describe('what a study learned', () => {
  const open = async (extra: object) => {
    const studied = {
      ...study,
      skillDraft: { description: '', instructions: 'cut fast' },
      ...extra,
    };
    engine.learnSession.mockResolvedValue({ learnSession: studied, edits: [] });
    await press('daylight');
  };
  const learned = () => page.querySelector('section[aria-label="What was learned"]');

  it('lists the rules and the note, as plain text', async () => {
    await open({
      review: {
        finishedCount: 3,
        choices: [{ rule: '<img src=x> Open directly.', videoIds: ['a', 'b'] }],
        note: '<b>Music</b> differed.',
      },
    });
    expect([...learned()!.querySelectorAll('li')].map((li) => li.textContent?.trim())).toEqual([
      '<img src=x> Open directly. in 2 of 3 videos',
    ]);
    expect(learned()!.textContent).toContain('<b>Music</b> differed.');
    expect(learned()!.querySelector('img, b')).toBeNull();
    expect(page.textContent).not.toContain('videos changed');
  });

  it('says when the videos changed since the draft, and offers to study again', async () => {
    await open({ needsStudy: true });
    expect(learned()).toBeNull();
    expect(page.textContent).toContain('The videos changed since this draft was made.');
    expect(button('Study again')).toBeDefined();
    // The draft was learnt from other videos than the study now holds.
    expect((button('Save as a style') as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('a project style', () => {
  const choose = async (select: HTMLSelectElement, value: string) => {
    select.value = value;
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
  };

  it('asks before it replaces a guide written another way', async () => {
    engine.projects.mockResolvedValue({ projects: [{ id: 'p1', name: 'Trip' }] });
    engine.project.mockResolvedValue({ project: { styleGuide: { name: 'Brand book' } } });
    engine.saveStyleGuide.mockResolvedValue({});
    const part = mountUi(ProjectStyle as never, { guides: [{ id: 'sg_1', name: 'daylight' }] });
    await settle();
    await choose(part.querySelector('select')!, 'p1');
    await choose(part.querySelectorAll('select')[1]!, 'sg_1');
    expect(engine.saveStyleGuide).not.toHaveBeenCalled();
    (part.querySelector('button.btn-danger') as HTMLButtonElement).click();
    await settle();
    expect(engine.saveStyleGuide).toHaveBeenCalledWith('p1', {
      name: 'daylight',
      text: expect.stringContaining('@daylight'),
    });
  });
});
