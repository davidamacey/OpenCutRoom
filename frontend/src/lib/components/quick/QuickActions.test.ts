// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ChatStore } from '#lib/chat/chatStore.svelte.js';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import QuickActions from './QuickActions.svelte';

const mocks = vi.hoisted(() => {
  const human = { type: 'human', id: 'usr_1', name: 'Sam' };
  const data = { tasks: [] as unknown[], changes: [] as unknown[] };
  const skill = (name: string) => ({
    id: `skl_${name}`,
    name,
    description: name,
    enabled: true,
    content: '',
  });
  return {
    human,
    data,
    engine: {
      tasks: vi.fn(async () => ({ tasks: data.tasks, conversation: {} })),
      changes: vi.fn(async () => ({ changes: data.changes })),
      hosts: vi.fn(async () => ({
        hosts: [
          {
            id: 'hst_1',
            online: true,
            agents: [{ id: 'claude', installed: true, loggedIn: true, models: ['opus'] }],
          },
        ],
      })),
      skills: vi.fn(async () => ({
        skills: ['dialogue-pass', 'tighten-pauses', 'beat-cut', 'script-cut'].map(skill),
      })),
      createTask: vi.fn(async (_project: string, body: Record<string, unknown>) => ({
        task: {
          ...body,
          id: 'tsk_new',
          projectId: 'prj_1',
          state: 'queued',
          createdBy: human,
          changeIds: [],
          createdAt: '2026-12-22T12:00:00.000Z',
        },
      })),
      cancelTask: vi.fn(),
      retryTask: vi.fn(),
      answerTask: vi.fn(),
    },
    session: {
      projectId: 'prj_1',
      project: { id: 'prj_1', branch: 'main', media: [] as unknown[] },
      timeline: { version: 'ver_1', tracks: [] },
      playhead: 4,
      range: null as { start: number; end: number } | null,
      selectedClipIds: [] as string[],
      seek: vi.fn(),
    },
  };
});

vi.mock('#lib/editor/session.svelte.js', () => ({ editorSession: () => withPlace(mocks.session) }));
// The editor makes one chat store and starts it; the panel only reads it.
const shared = vi.hoisted(() => ({ chat: null as unknown }));
vi.mock('#lib/editor/shared.js', () => ({ chatStore: () => shared.chat }));
vi.mock('#lib/engine/client.js', () => ({
  engine: mocks.engine,
  engineError: (e: Error) => e.message,
}));
vi.mock('#lib/engine/events.svelte.js', () => ({
  engineEvents: { subscribe: () => () => {}, on: () => () => {} },
}));

const run = (target: HTMLElement, label: string) =>
  target.querySelector<HTMLButtonElement>(`button[aria-label="Run ${label}"]`)!;

async function open() {
  const chat = new ChatStore('prj_1');
  shared.chat = chat;
  void chat.load();
  const target = mountUi(QuickActions as never);
  await vi.waitFor(() => expect(run(target, 'Remove fillers and retakes').disabled).toBe(false));
  return target;
}

describe('QuickActions', () => {
  afterEach(() => vi.unstubAllGlobals());

  beforeEach(() => {
    vi.clearAllMocks();
    // `GET /api/assistant`: no default named.
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify({ default_model: { choice: null } })))
    );
    mocks.data.tasks = [];
    mocks.data.changes = [];
    mocks.session.project.media = [];
    mocks.session.range = null;
    mocks.session.selectedClipIds = [];
  });

  it("reads the chat through the editor's one store, not a second one of its own", async () => {
    await open();
    expect(mocks.engine.tasks).toHaveBeenCalledTimes(1);
    expect(mocks.engine.hosts).toHaveBeenCalledTimes(1);
  });

  it('says it is the default model that is missing, not one the project never had', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(
            JSON.stringify({ default_model: { choice: { agent: 'claude', model: 'claude-x' } } })
          )
      )
    );
    const chat = new ChatStore('prj_1');
    shared.chat = chat;
    void chat.load();
    const target = mountUi(QuickActions as never);
    await vi.waitFor(() => expect(target.textContent).toContain('default model is not offered'));
    expect(target.textContent).not.toContain('project’s model');
    expect(run(target, 'Remove fillers and retakes').disabled).toBe(true);
  });

  it('sends one request with the skill, the options and the place, then shows it running', async () => {
    mocks.session.range = { start: 3, end: 8 };
    const target = await open();
    run(target, 'Remove fillers and retakes').click();
    await vi.waitFor(() => expect(mocks.engine.createTask).toHaveBeenCalled());
    expect(mocks.engine.createTask).toHaveBeenCalledWith('prj_1', {
      kind: 'edit',
      agent: 'claude',
      model: 'opus',
      instruction: [
        '/dialogue-pass Clean up what is said and leave the pauses as they are.',
        'Cut filler words and repeated or abandoned takes.',
        'Cut what gets in the way of following the speaker.',
        'Work only on the marked stretch of the timeline.',
      ].join('\n'),
      context: {
        skillIds: ['skl_dialogue-pass'],
        version: 'ver_1',
        time: 3,
        end: 8,
        markedRange: { version: 'ver_1', start: 3, end: 8 },
      },
    });
    await vi.waitFor(() => expect(target.textContent).toContain('Queued'));
    expect(run(target, 'Remove fillers and retakes').disabled).toBe(true);
  });

  it('sends the option the editor picked', async () => {
    const target = await open();
    const select = target.querySelector<HTMLSelectElement>(
      'select[aria-label="Silences longer than"]'
    )!;
    select.value = '2';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    run(target, 'Remove silences').click();
    await vi.waitFor(() => expect(mocks.engine.createTask).toHaveBeenCalled());
    expect(mocks.engine.createTask.mock.calls[0][1].instruction).toContain('longer than 2 seconds');
  });

  it('holds the music actions until the project has music', async () => {
    const target = await open();
    expect(run(target, 'Cut to the beat').disabled).toBe(true);
    expect(target.textContent).toContain('Add a music file to the project first.');
  });

  it('takes a pasted script, and sends it for review with nothing approved on its own', async () => {
    const target = await open();
    expect(run(target, 'Rough cut from a script').disabled).toBe(true);
    const box = target.querySelector<HTMLTextAreaElement>('textarea[aria-label="Script"]')!;
    box.value = 'Line one.\nLine two.';
    box.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    run(target, 'Rough cut from a script').click();
    await vi.waitFor(() => expect(mocks.engine.createTask).toHaveBeenCalled());
    const body = mocks.engine.createTask.mock.calls[0][1];
    expect(body.instruction).toContain('Line one.\nLine two.');
    expect(JSON.stringify(body)).not.toContain('autoApprove');
  });

  it("shows a finished run's change and seeks to it", async () => {
    mocks.data.tasks = [
      {
        id: 'tsk_1',
        projectId: 'prj_1',
        kind: 'edit',
        agent: 'claude',
        instruction: '/tighten-pauses Remove the silences only.\nWork on the whole edit.',
        context: {},
        state: 'done',
        reply: 'Cut <b>4</b> silences.',
        createdBy: mocks.human,
        changeIds: ['chg_1'],
        createdAt: '2026-12-22T10:00:00.000Z',
      },
    ];
    mocks.data.changes = [
      {
        id: 'chg_1',
        projectId: 'prj_1',
        taskId: 'tsk_1',
        state: 'ready',
        description: 'Removed four silences',
        noteIds: [],
        ranges: [{ start: 12, end: 14 }],
        createdAt: '2026-12-22T10:01:00.000Z',
      },
    ];
    const target = await open();
    await vi.waitFor(() => expect(target.textContent).toContain('Removed four silences'));
    expect(target.textContent).toContain('Needs review');
    expect(target.textContent).toContain('Cut <b>4</b> silences.');
    const show = [...target.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('Show at')
    )!;
    show.click();
    expect(mocks.session.seek).toHaveBeenCalledWith(12);
  });
});
