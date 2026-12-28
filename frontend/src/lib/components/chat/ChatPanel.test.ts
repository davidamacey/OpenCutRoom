// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ChatStore } from '#lib/chat/chatStore.svelte.js';
import { defaultModel } from '#lib/chat/defaultModel.svelte.js';
import { withPlace } from '#lib/test/editorPlace.js';
import { mountUi } from '#lib/test/mountUi.js';
import ChatPanel from './ChatPanel.svelte';

const mocks = vi.hoisted(() => {
  const human = { type: 'human', id: 'usr_1', name: 'Sam' };
  const task = {
    id: 'tsk_1',
    projectId: 'prj_1',
    kind: 'edit',
    agent: 'claude',
    instruction: 'Cut the <b>intro</b>',
    context: {},
    state: 'waiting_for_user',
    createdBy: human,
    changeIds: [],
    question: 'Which take?',
    questionChoices: ['First', 'Second'],
    createdAt: '2026-12-22T10:00:00.000Z',
  };
  return {
    task,
    engine: {
      tasks: vi.fn(async () => ({ tasks: [task], conversation: {} })),
      changes: vi.fn(async () => ({ changes: [] })),
      hosts: vi.fn(async () => ({
        hosts: [
          {
            id: 'hst_1',
            online: true,
            agents: [{ id: 'claude', installed: true, loggedIn: true, models: ['opus', 'haiku'] }],
          },
        ],
      })),
      skills: vi.fn(async () => ({
        skills: [
          {
            id: 'skl_1',
            name: 'captions',
            description: 'Add captions',
            enabled: true,
            content: '',
          },
        ],
      })),
      answerTask: vi.fn(async () => ({ task: { ...task, state: 'queued', question: null } })),
      createTask: vi.fn(async () => ({
        task: { ...task, id: 'tsk_2', state: 'queued', question: null, instruction: 'new' },
      })),
    },
    session: {
      projectId: 'prj_1',
      project: { id: 'prj_1', branch: 'main', media: [] },
      timeline: { version: 'ver_1', tracks: [] },
      playhead: 4,
      range: null,
      selectedClipIds: [],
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

async function open() {
  const chat = new ChatStore('prj_1');
  shared.chat = chat;
  void chat.load();
  const target = mountUi(ChatPanel as never);
  await vi.waitFor(() => expect(target.textContent).toContain('Which take?'));
  return target;
}

function type(target: HTMLElement, text: string) {
  const box = target.querySelector('textarea')!;
  box.focus();
  box.value = text;
  box.setSelectionRange(text.length, text.length);
  box.dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
  return box;
}

const button = (target: HTMLElement, label: string) =>
  [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!;

describe('ChatPanel', () => {
  /** `GET /api/assistant`, as far as the chat reads it. */
  const defaults = (choice: unknown) =>
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response(JSON.stringify({ default_model: { choice } })))
    );

  beforeEach(() => {
    vi.clearAllMocks();
    defaultModel.state = 'idle';
    defaultModel.choice = null;
    defaults(null);
  });
  afterEach(() => vi.unstubAllGlobals());

  it("reads the chat through the editor's one store and opens the latest thread", async () => {
    await open();
    expect(mocks.engine.tasks).toHaveBeenCalledTimes(1);
  });

  it('shows the thread, its words as text, and answers with a choice', async () => {
    const target = await open();
    expect(target.textContent).toContain('Cut the <b>intro</b>');
    expect(target.querySelector('li b')).toBeNull();
    button(target, 'Second').click();
    await vi.waitFor(() => expect(mocks.engine.answerTask).toHaveBeenCalled());
    expect(mocks.engine.answerTask).toHaveBeenCalledWith('tsk_1', 'Second', undefined, undefined, {
      expectedQuestion: { question: 'Which take?', questionAt: undefined },
    });
  });

  it('shows a choice the model repeated twice without breaking the list', async () => {
    const choices = mocks.task.questionChoices;
    mocks.task.questionChoices = ['Again', 'Again'];
    try {
      const target = await open();
      expect(
        [...target.querySelectorAll('button')].filter((b) => b.textContent?.trim() === 'Again')
      ).toHaveLength(2);
    } finally {
      mocks.task.questionChoices = choices;
    }
  });

  it('does not say no assistant is connected while the hosts are still being read', async () => {
    mocks.engine.hosts.mockImplementationOnce(() => new Promise(() => {}));
    const target = await open();
    button(target, 'New').click();
    await vi.waitFor(() => expect(target.textContent).toContain('Ask for an edit'));
    expect(target.textContent).not.toContain('No assistant is connected');
  });

  it('completes a skill and sends it with its id, the playhead and the version', async () => {
    const target = await open();
    button(target, 'New').click();
    await vi.waitFor(() => expect(target.textContent).toContain('Ask for an edit'));
    target.querySelector('textarea')!.focus();
    // The skills are read on the composer's first focus.
    await vi.waitFor(() => expect(mocks.engine.skills).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
    const box = type(target, '/cap');
    expect(target.querySelector('[role="option"]')?.textContent).toContain('/captions');
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() => expect(box.value).toBe('/captions '));
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() => expect(mocks.engine.createTask).toHaveBeenCalled());
    expect(mocks.engine.createTask).toHaveBeenCalledWith('prj_1', {
      kind: 'edit',
      agent: 'claude',
      model: 'opus',
      instruction: '/captions',
      context: { skillIds: ['skl_1'], version: 'ver_1', time: 4 },
    });
    await vi.waitFor(() => expect(box.value).toBe(''));
  });

  it("starts a new chat on the owner's default model and says which that is", async () => {
    defaults({ agent: 'claude', model: 'claude-haiku-5-5' });
    const target = await open();
    button(target, 'New').click();
    flushSync();
    const picker = target.querySelector<HTMLSelectElement>('select[aria-label="Model"]')!;
    await vi.waitFor(() => expect(picker.value).toBe('claude:haiku'));
    expect(picker.selectedOptions[0]!.textContent).toBe('haiku (default)');
    const box = type(target, 'tighten it');
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() => expect(mocks.engine.createTask).toHaveBeenCalled());
    expect(mocks.engine.createTask.mock.calls[0]).toMatchObject(['prj_1', { model: 'haiku' }]);
  });

  it('sends one request with Double-check, then turns it off again', async () => {
    const target = await open();
    const toggle = () => target.querySelector<HTMLButtonElement>('[role="switch"]');
    // The thread shown waits for an answer, which is not an edit of its own.
    expect(toggle()).toBeNull();
    button(target, 'New').click();
    flushSync();
    expect(toggle()!.getAttribute('aria-checked')).toBe('false');
    toggle()!.click();
    flushSync();
    expect(toggle()!.getAttribute('aria-checked')).toBe('true');
    const box = type(target, 'tighten it');
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() => expect(mocks.engine.createTask).toHaveBeenCalled());
    expect(mocks.engine.createTask.mock.calls[0]).toMatchObject([
      'prj_1',
      { context: { doubleCheck: true } },
    ]);
    await vi.waitFor(() => expect(box.value).toBe(''));
    expect(toggle()!.getAttribute('aria-checked')).toBe('false');
  });

  it('keeps Double-check on when the request could not be sent', async () => {
    mocks.engine.createTask.mockRejectedValueOnce(new Error('offline'));
    const target = await open();
    button(target, 'New').click();
    flushSync();
    const toggle = target.querySelector<HTMLButtonElement>('[role="switch"]')!;
    toggle.click();
    const box = type(target, 'tighten it');
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() => expect(target.textContent).toContain('offline'));
    expect(toggle.getAttribute('aria-checked')).toBe('true');
  });

  it('chooses no model itself when the default cannot be read', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => new Response('{}', { status: 500 }))
    );
    const target = await open();
    button(target, 'New').click();
    await vi.waitFor(() => expect(target.textContent).toContain('default model could not be read'));
    expect(target.querySelector<HTMLSelectElement>('select[aria-label="Model"]')!.value).toBe('');
  });

  it('keeps the draft and says why a command cannot be sent', async () => {
    const target = await open();
    button(target, 'New').click();
    flushSync();
    const box = type(target, '/nothing here');
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() =>
      expect(target.textContent).toContain('No enabled skill named /nothing.')
    );
    expect(box.value).toBe('/nothing here');
    expect(mocks.engine.createTask).not.toHaveBeenCalled();
  });
});
