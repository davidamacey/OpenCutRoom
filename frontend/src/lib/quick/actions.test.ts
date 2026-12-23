import type { MediaAsset } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import {
  actionOfRequest,
  blockedReason,
  instructionFor,
  QUICK_ACTIONS,
  type QuickContext,
} from './actions.js';

const context = (over: Partial<QuickContext> = {}): QuickContext => ({
  range: null,
  clipIds: [],
  media: [],
  ...over,
});
const action = (id: string) => QUICK_ACTIONS.find((a) => a.id === id)!;
const music = { id: 'med_1', kind: 'audio', name: 'summer "theme".mp3' } as MediaAsset;

describe('instructionFor', () => {
  it.each([
    ['remove-silences', 'tighten-pauses', 'longer than 1 second'],
    ['remove-fillers', 'dialogue-pass', 'filler words and repeated or abandoned takes'],
    ['tighten-pauses', 'tighten-pauses', 'about 0.15 seconds'],
    ['vertical-short', 'vertical-short', '9:16'],
    ['highlight-reel', 'highlight-reel', 'Choose the length'],
    ['beat-cut', 'beat-cut', 'every bar'],
    ['broll', 'broll-from-library', 'a few'],
    ['music-under-speech', 'music-under-speech', 'about 18 dB'],
  ])('%s calls /%s with its defaults', (id, command, detail) => {
    const text = instructionFor(action(id), {}, context());
    expect(text.split('\n')[0]).toBe(`/${command} ${action(id).lead}`);
    expect(text).toContain(detail);
    expect(text).toContain('Work on the whole edit.');
  });

  it('covers every action in the table above', () => {
    expect(QUICK_ACTIONS.map((a) => a.id)).toHaveLength(8);
    expect(new Set(QUICK_ACTIONS.map((a) => a.lead)).size).toBe(8);
  });

  it('says the chosen options, and falls back to the default for a value it does not offer', () => {
    const picked = instructionFor(action('remove-silences'), { longer: '2' }, context());
    expect(picked).toContain('longer than 2 seconds');
    const unknown = instructionFor(action('remove-silences'), { longer: '99' }, context());
    expect(unknown).toContain('longer than 1 second');
  });

  it('scopes to the marked range before the selection, and to the selection without one', () => {
    const range = { start: 2, end: 9 };
    const marked = instructionFor(
      action('remove-fillers'),
      {},
      context({ range, clipIds: ['c1'] })
    );
    expect(marked).toContain('Work only on the marked stretch of the timeline.');
    expect(marked).not.toContain('selected');
    const selected = instructionFor(action('remove-fillers'), {}, context({ clipIds: ['c1'] }));
    expect(selected).toContain('Work only on the selected clips.');
  });

  it("tightens a passage with Scarlet's own command", () => {
    const here = instructionFor(action('tighten-pauses'), { where: 'here' }, context());
    expect(here.startsWith('/tighten-pauses-here ')).toBe(true);
    expect(here).toContain('Work on the passage around the playhead.');
    const ranged = instructionFor(
      action('tighten-pauses'),
      {},
      context({ range: { start: 1, end: 2 } })
    );
    expect(ranged.startsWith('/tighten-pauses-here ')).toBe(true);
  });

  it('names the chosen music on one line, by its id', () => {
    const text = instructionFor(
      action('beat-cut'),
      { music: 'med_1' },
      context({ media: [music] })
    );
    expect(text).toContain('Use the music file "summer \\"theme\\".mp3" (media id med_1).');
  });

  it("adds the editor's own words as one line", () => {
    const text = instructionFor(action('broll'), { topic: '  the beach\nand dogs ' }, context());
    expect(text).toContain('Look for: the beach and dogs.');
    expect(instructionFor(action('broll'), { topic: '   ' }, context())).not.toContain('Look for');
  });
});

describe('blockedReason', () => {
  it('needs a music file for the music actions only', () => {
    expect(blockedReason(action('beat-cut'), context())).toContain('music');
    expect(blockedReason(action('music-under-speech'), context())).toContain('music');
    expect(blockedReason(action('beat-cut'), context({ media: [music] }))).toBeUndefined();
    expect(blockedReason(action('remove-fillers'), context())).toBeUndefined();
  });
});

describe('actionOfRequest', () => {
  it('recognises what an action sent, by either command', () => {
    for (const a of QUICK_ACTIONS) {
      expect(actionOfRequest(instructionFor(a, {}, context()))?.id).toBe(a.id);
    }
    const here = instructionFor(action('tighten-pauses'), { where: 'here' }, context());
    expect(actionOfRequest(here)?.id).toBe('tighten-pauses');
  });

  it('leaves what was typed in the chat alone', () => {
    expect(actionOfRequest('/dialogue-pass cut it down')).toBeUndefined();
    expect(actionOfRequest(action('broll').lead)).toBeUndefined();
  });
});
