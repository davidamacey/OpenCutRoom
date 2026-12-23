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
    changeRecord: vi.fn(),
    ...over,
  } as unknown as TimelineEngine;
}

const ops = [{ op: 'removeClip' as const, clipId: 'a' }];

describe('saveOps', () => {
  it('says which version the save made, so the page can tell when it has read it', async () => {
    const e = engine({
      proposeChangeSummary: vi
        .fn()
        .mockResolvedValue({ change: { id: 'c1', state: 'approved', toVersion: 'v8' } }),
    });
    expect(await saveOps(e, 'p1', 'v7', ops, 'x')).toEqual({ ok: true, version: 'v8' });
  });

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

/** A version list whose saves each name their change, and the changes by id. */
function stored(...saves: [version: string, change: object, revertsVersion?: string][]) {
  const versions = [
    { version: 'root', parent: null as string | null },
    ...saves.map(([version, , revertsVersion], i) => ({
      version,
      parent: i ? saves[i - 1][0] : 'root',
      revertsVersion,
      changeId: `c_${version}`,
    })),
  ];
  const changes = new Map(saves.map(([version, change]) => [`c_${version}`, change]));
  return engine({
    versions: vi.fn().mockResolvedValue({ versions }),
    changeRecord: vi.fn(async (id: string) => ({ change: changes.get(id) })),
  });
}

const byHand = (op: object) => ({
  author: { type: 'human', name: 'Sam' },
  reason: HAND_EDIT,
  ops: [op],
});
const cut = byHand({ op: 'removeClip', clipId: 'a' });
const trackSwitch = (patch: object) => byHand({ op: 'updateTrack', trackId: 'v1', patch });
const at = (head: string) => ({ id: 'p1', head, branch: undefined, branchId: 'b1' });

describe('historyStep and track switches', () => {
  it.each(['locked', 'solo', 'muted', 'hidden'])(
    'undoes the edit before a %s switch, leaving the switch alone',
    async (field) => {
      const e = stored(['e1', cut], ['s1', trackSwitch({ [field]: true })]);
      expect(await historyStep(e, at('s1'), 'undo')).toEqual({ ok: true });
      expect(e.historyEdit).toHaveBeenCalledWith('p1', 'e1', 'revert', 's1', 'main', {
        branchId: 'b1',
      });
    }
  );

  it('has nothing to undo where only switches were set', async () => {
    const e = stored(['s1', trackSwitch({ locked: true })], ['s2', trackSwitch({ locked: false })]);
    expect(await historyStep(e, at('s2'), 'undo')).toEqual({
      ok: false,
      message: 'Nothing to undo.',
    });
    expect(e.historyEdit).not.toHaveBeenCalled();
  });

  it('still redoes after a switch is set on an undone edit', async () => {
    const e = stored(['e1', cut], ['r1', cut, 'e1'], ['s1', trackSwitch({ muted: true })]);
    expect(await historyStep(e, at('s1'), 'redo')).toEqual({ ok: true });
    expect(e.historyEdit).toHaveBeenCalledWith('p1', 'r1', 'revert', 's1', 'main', {
      branchId: 'b1',
    });
  });

  it('undoes a level change, and a mute the assistant made', async () => {
    const level = stored(['e1', trackSwitch({ volume: 0.5 })]);
    await historyStep(level, at('e1'), 'undo');
    expect(level.historyEdit).toHaveBeenCalled();
    const assistant = {
      ...trackSwitch({ muted: true }),
      author: { type: 'agent', name: 'Claude' },
    };
    const muted = stored(['e1', assistant]);
    await historyStep(muted, at('e1'), 'undo');
    expect(muted.historyEdit).toHaveBeenCalled();
  });
});
