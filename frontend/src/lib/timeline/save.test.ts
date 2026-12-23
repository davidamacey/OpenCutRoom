import { describe, expect, it, vi } from 'vitest';
import { ScarletApiError } from '@scarlet/shared';
import { HAND_EDIT } from './handEdit';
import { historyStep, saveOps, type TimelineEngine } from './save';

// The engine client module reads the page's address on load.
vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));

function engine(over: Partial<Record<keyof TimelineEngine, unknown>> = {}): TimelineEngine {
  return {
    proposeChangeSummary: vi.fn().mockResolvedValue({ change: { id: 'c1', state: 'approved' } }),
    versions: vi.fn().mockResolvedValue({
      versions: [
        { version: 'root', parent: null },
        { version: 'e1', parent: 'root' },
      ],
    }),
    historyEdit: vi.fn().mockResolvedValue({}),
    ...over,
  } as unknown as TimelineEngine;
}

const ops = [{ op: 'removeClip' as const, clipId: 'a' }];

describe('saveOps', () => {
  it('sends the ops on the version they were made on, applied at once, naming no branch', async () => {
    const e = engine();
    expect(await saveOps(e, 'p1', 'v7', ops, 'Delete a clip')).toEqual({ ok: true });
    expect(e.proposeChangeSummary).toHaveBeenCalledWith('p1', {
      fromVersion: 'v7',
      ops,
      description: 'Delete a clip',
      autoApprove: true,
      // Marks the change as the editor's own, so it is no review card and no chat.
      reason: HAND_EDIT,
    });
  });

  it('reports why the engine refused, as when it cannot merge the edit', async () => {
    const e = engine({
      proposeChangeSummary: vi.fn().mockRejectedValue(new Error("This change can't be merged")),
    });
    expect(await saveOps(e, 'p1', 'v7', ops, 'x')).toEqual({
      ok: false,
      message: "This change can't be merged",
    });
  });

  it('reports a save the engine answered but did not apply, as when the merge met a conflict', async () => {
    const e = engine({
      proposeChangeSummary: vi.fn().mockResolvedValue({
        change: { id: 'c1', state: 'pending' },
        notApplied: { reason: 'The video changed under this edit.', currentVersion: 'v8' },
      }),
    });
    expect(await saveOps(e, 'p1', 'v7', ops, 'Trim a clip')).toEqual({
      ok: false,
      message: 'The video changed under this edit.',
    });
  });
});

describe('historyStep', () => {
  const project = { id: 'p1', head: 'e1', branch: undefined, branchId: 'b1' };

  it('reverts the newest edit against the head it read', async () => {
    const e = engine();
    expect(await historyStep(e, project, 'undo')).toEqual({ ok: true });
    expect(e.historyEdit).toHaveBeenCalledWith('p1', 'e1', 'revert', 'e1', 'main', {
      branchId: 'b1',
    });
  });

  it('says when there is nothing to redo', async () => {
    const e = engine();
    expect(await historyStep(e, project, 'redo')).toEqual({
      ok: false,
      message: 'Nothing to redo.',
    });
    expect(e.historyEdit).not.toHaveBeenCalled();
  });

  it('reads the project again and tries once more when an assistant save moved the head', async () => {
    const e = engine({
      versions: vi.fn().mockResolvedValue({
        versions: [
          { version: 'root', parent: null },
          { version: 'e1', parent: 'root' },
          { version: 'ai', parent: 'e1' },
        ],
      }),
      historyEdit: vi
        .fn()
        .mockRejectedValueOnce(
          new ScarletApiError(409, 'cut_changed', 'The video changed. Try again.')
        )
        .mockResolvedValueOnce({}),
    });
    const reread = vi.fn().mockResolvedValue({ ...project, head: 'ai' });
    expect(await historyStep(e, project, 'undo', reread)).toEqual({ ok: true });
    expect(reread).toHaveBeenCalledTimes(1);
    expect(e.historyEdit).toHaveBeenLastCalledWith('p1', 'ai', 'revert', 'ai', 'main', {
      branchId: 'b1',
    });
  });

  it('has nothing to step through before the project is read', async () => {
    const e = engine();
    expect(await historyStep(e, null, 'undo')).toEqual({ ok: false, message: 'Nothing to undo.' });
  });
});
