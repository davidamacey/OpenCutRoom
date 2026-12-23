// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { emptyTimeline } from '@scarlet/timeline';
import { EditorSession } from '#lib/editor/session.svelte.js';
import { engine } from '#lib/engine/client.js';
import { toast } from '#lib/stores/toast.svelte.js';
import { TimelineController } from '#lib/timeline/controller.svelte.js';
import { item } from './itemFixture.js';
import { ReviewState } from './review.svelte.js';

vi.mock('#lib/engine/client.js', () => ({
  engine: {
    workspace: vi.fn(),
    workspaceState: vi.fn(),
    approveChange: vi.fn(),
    rejectChange: vi.fn(),
    keepEdits: vi.fn(),
    editAction: vi.fn(),
    reviseChange: vi.fn(),
    createTask: vi.fn(),
    settings: vi.fn(),
    hosts: vi.fn(),
    proposeChangeSummary: vi.fn(),
    timeline: vi.fn(),
  },
  engineError: (e: unknown) => (e as Error).message,
}));

const api = vi.mocked(engine, true);

function editor(chatModel?: { agent: 'lmstudio' | 'ollama' | 'claude'; model?: string }) {
  const session = new EditorSession('project');
  session.timeline = { ...emptyTimeline('project'), version: 'head' };
  if (chatModel) session.project = { id: 'project', chatModel } as never;
  const controller = new TimelineController(session, engine);
  return { session, controller, review: new ReviewState(session, controller) };
}

const setup = (chatModel?: Parameters<typeof editor>[0]) => editor(chatModel).review;

const hostsWith = (...agents: object[]) =>
  ({
    hosts: [{ id: 'h', userId: 'u', name: 'server', platform: 'linux', online: true, agents }],
  }) as never;

beforeEach(() => {
  vi.clearAllMocks();
  toast.items = [];
  api.workspaceState.mockResolvedValue({ edits: { items: [], total: 0 } } as never);
  api.workspace.mockRejectedValue(new Error('not needed'));
});

describe('keeping', () => {
  it('approves a change that is still waiting and says what happened', async () => {
    api.approveChange.mockResolvedValue({ outcome: 'rebased' } as never);
    await setup().keep(item({ itemType: 'pending_change' }));
    expect(api.approveChange).toHaveBeenCalledWith('change');
    expect(api.keepEdits).not.toHaveBeenCalled();
    expect(toast.items.map((t) => t.text)).toEqual(['Kept, applied onto the newer cut.']);
  });

  it('says a keep that could not be applied, or was sent back, is not a success', async () => {
    api.approveChange.mockResolvedValueOnce({ outcome: 'conflict' } as never);
    await setup().keep(item({ itemType: 'pending_change' }));
    api.approveChange.mockResolvedValueOnce({ outcome: 'sent_back' } as never);
    await setup().keep(item({ itemType: 'pending_change' }));
    expect(toast.items.map((t) => [t.kind, t.text])).toEqual([
      ['error', 'It could not be applied to the current cut.'],
      ['info', 'It overlaps a newer edit, so the assistant is redoing it.'],
    ]);
  });

  it('records a keep of an applied edit under its review identity', async () => {
    await setup().keep(item({ reviewRef: { changeId: 'first', spot: 2 }, check: 'Listen' }));
    expect(api.keepEdits).toHaveBeenCalledWith('project', {
      threadId: 'thread',
      version: 'head',
      edits: [
        {
          changeId: 'first',
          spot: 2,
          label: 'Cut a pause',
          check: 'Listen',
          range: { start: 1, end: 2 },
        },
      ],
    });
    expect(api.approveChange).not.toHaveBeenCalled();
  });
});

describe('rejecting', () => {
  it("shows the engine's reason when it cannot put an edit back itself", async () => {
    api.editAction.mockResolvedValue({
      needsManualEdit: true,
      reason: 'A later edit moved it.',
    } as never);
    await setup().reject(item({}));
    expect(api.editAction).toHaveBeenCalledWith('project', {
      action: 'reject_edit',
      branch: 'main',
      edits: [{ changeId: 'change', spot: 0, threadId: 'thread' }],
    });
    expect(toast.items.map((t) => [t.kind, t.text])).toEqual([['error', 'A later edit moved it.']]);
  });
});

describe('revising', () => {
  it("asks the project's pinned model about one applied edit, not the engine default", async () => {
    api.settings.mockResolvedValue({ settings: { defaultAgent: 'claude' } } as never);
    api.hosts.mockResolvedValue(
      hostsWith(
        { id: 'claude', installed: true, loggedIn: true, models: ['opus'] },
        { id: 'lmstudio', installed: true, models: ['local-model'] }
      )
    );
    const review = setup({ agent: 'lmstudio', model: 'local-model' });
    await expect(review.revise(item({ spot: 3 }), 'Keep the laugh')).resolves.toBe(true);
    expect(api.createTask).toHaveBeenCalledWith(
      'project',
      expect.objectContaining({
        agent: 'lmstudio',
        model: 'local-model',
        instruction: 'Keep the laugh',
        context: expect.objectContaining({ threadId: 'thread', changeId: 'change', editIndex: 3 }),
      })
    );
  });

  it('refuses to revise when the pinned model is not available', async () => {
    api.settings.mockResolvedValue({ settings: { defaultAgent: 'claude' } } as never);
    api.hosts.mockResolvedValue(
      hostsWith({ id: 'claude', installed: true, loggedIn: true, models: ['opus'] })
    );
    const review = setup({ agent: 'ollama', model: 'gone' });
    await expect(review.revise(item({ spot: 3 }), 'Shorter')).resolves.toBe(false);
    expect(api.createTask).not.toHaveBeenCalled();
    expect(toast.items.map((t) => t.kind)).toEqual(['error']);
  });

  it('keeps the words when sending fails', async () => {
    api.reviseChange.mockRejectedValue(new Error('No assistant is connected.'));
    await expect(setup().revise(item({ itemType: 'pending_change' }), 'Shorter')).resolves.toBe(
      false
    );
  });
});

describe('deciding while a timeline edit is saving', () => {
  /** A save that waits to be finished; the workspace then holds the version it made. */
  function slowSave() {
    let finish = () => {};
    const gate = new Promise<void>((resolve) => (finish = resolve));
    const order: string[] = [];
    api.proposeChangeSummary.mockImplementation(async () => {
      await gate;
      order.push('edit saved');
      api.workspace.mockResolvedValue({
        project: { id: 'project' },
        timeline: { ...emptyTimeline('project'), version: 'edited' },
      } as never);
      return { change: { id: 'mine' } } as never;
    });
    return { finish: () => finish(), order };
  }

  const mute = ({ controller, session }: ReturnType<typeof editor>) =>
    controller.toggleTrack(session.timeline!.tracks[0]!, 'muted');

  it.each(['keep', 'reject'] as const)('sends %s after the save, not dropping it', async (act) => {
    const { finish, order } = slowSave();
    api.approveChange.mockImplementation(async () => {
      order.push('decided');
      return { outcome: 'rebased' } as never;
    });
    api.rejectChange.mockImplementation(async () => {
      order.push('decided');
      return {} as never;
    });
    const ctx = editor();
    const edit = mute(ctx);
    const decided = ctx.review[act](item({ itemType: 'pending_change' }));
    await vi.waitFor(() => expect(api.proposeChangeSummary).toHaveBeenCalled());
    expect(order).toEqual([]);
    finish();
    await Promise.all([edit, decided]);

    expect(order).toEqual(['edit saved', 'decided']);
    expect(toast.items).toHaveLength(1);
    expect(ctx.review.busy).toBeNull();
    expect(ctx.controller.busy).toBe(false);
  });

  it('keeps an applied edit on the version the save made', async () => {
    const { finish } = slowSave();
    const ctx = editor();
    const edit = mute(ctx);
    const kept = ctx.review.keep(item({}));
    finish();
    await Promise.all([edit, kept]);
    expect(api.keepEdits).toHaveBeenCalledWith(
      'project',
      expect.objectContaining({ version: 'edited' })
    );
  });

  it('holds an edit made after the decision until the decision is in', async () => {
    let finish = () => {};
    api.rejectChange.mockImplementation(
      () => new Promise((resolve) => (finish = () => resolve({} as never)))
    );
    api.proposeChangeSummary.mockResolvedValue({ change: { id: 'mine' } } as never);
    const ctx = editor();
    const decided = ctx.review.reject(item({ itemType: 'pending_change' }));
    const edit = mute(ctx);
    await vi.waitFor(() => expect(api.rejectChange).toHaveBeenCalled());
    expect(api.proposeChangeSummary).not.toHaveBeenCalled();
    finish();
    await Promise.all([decided, edit]);
    expect(api.proposeChangeSummary).toHaveBeenCalledTimes(1);
  });
});
