import { describe, expect, it, vi } from 'vitest';
import { HAND_EDIT } from '#lib/timeline/handEdit.js';
import { applyCut } from './cut.js';

// The engine client module, reached through the shared save, reads the page's address on load.
vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));

const ranges = [{ start: 1, end: 2 }];

describe('applyCut', () => {
  it("saves the editor's own cut, applied at once", async () => {
    const propose = vi.fn().mockResolvedValue({ change: { id: 'chg_1' } });
    await applyCut({ proposeChangeSummary: propose }, 'prj_1', 'ver_1', ranges, 'Cut “um”');
    expect(propose).toHaveBeenCalledWith('prj_1', {
      fromVersion: 'ver_1',
      ops: [{ op: 'rippleDelete', start: 1, end: 2 }],
      description: 'Cut “um”',
      autoApprove: true,
      reason: HAND_EDIT,
    });
  });

  it('says why a cut was not applied', async () => {
    const propose = vi.fn().mockResolvedValue({
      change: { id: 'chg_1' },
      notApplied: { reason: 'The footage changed.', currentVersion: 'ver_2' },
    });
    await expect(
      applyCut({ proposeChangeSummary: propose }, 'prj_1', 'ver_1', ranges, 'Cut')
    ).rejects.toThrow('The footage changed.');
  });
});
