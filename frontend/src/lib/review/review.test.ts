// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { emptyTimeline } from '@scarlet/timeline';
import { EditorSession } from '#lib/editor/session.svelte.js';
import { engine } from '#lib/engine/client.js';
import { toast } from '#lib/stores/toast.svelte.js';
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
  },
  engineError: (e: unknown) => (e as Error).message,
}));

const api = vi.mocked(engine, true);

function setup() {
  const session = new EditorSession('project');
  session.timeline = { ...emptyTimeline('project'), version: 'head' };
  return new ReviewState(session);
}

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
  it('asks the default assistant about one applied edit', async () => {
    api.settings.mockResolvedValue({ settings: { defaultAgent: 'lmstudio' } } as never);
    await expect(setup().revise(item({ spot: 3 }), 'Keep the laugh')).resolves.toBe(true);
    expect(api.createTask).toHaveBeenCalledWith(
      'project',
      expect.objectContaining({
        agent: 'lmstudio',
        instruction: 'Keep the laugh',
        context: expect.objectContaining({ threadId: 'thread', changeId: 'change', editIndex: 3 }),
      })
    );
  });

  it('keeps the words when sending fails', async () => {
    api.reviseChange.mockRejectedValue(new Error('No assistant is connected.'));
    await expect(setup().revise(item({ itemType: 'pending_change' }), 'Shorter')).resolves.toBe(
      false
    );
  });
});
