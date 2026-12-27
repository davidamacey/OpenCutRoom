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
    ['clips', 'clips', 'Choose how many clips'],
    ['chapters', 'chapters', 'Choose how many chapters'],
    ['multi-cam', 'multi-cam', 'Cut at a natural pace'],
    ['auto-mix', 'auto-mix', '-14 LUFS'],
    ['script-cut', 'script-cut', 'Use the best take of each line'],
    ['find-music', 'find-music', 'Look for music'],
  ])('%s calls /%s with its defaults', (id, command, detail) => {
    const text = instructionFor(action(id), {}, context());
    expect(text.split('\n')[0]).toBe(`/${command} ${action(id).lead}`);
    expect(text).toContain(detail);
    expect(text).toContain('Work on the whole edit.');
  });

  it('covers every action in the table above', () => {
    expect(QUICK_ACTIONS.map((a) => a.id)).toHaveLength(14);
    expect(new Set(QUICK_ACTIONS.map((a) => a.lead)).size).toBe(14);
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

describe('the options of the assistant actions', () => {
  it.each([
    ['clips', { count: '5' }, 'Make 5 clips.'],
    ['clips', { length: '30' }, 'about 30 seconds'],
    ['clips', { aspect: '9:16' }, 'Shape each 9:16.'],
    ['chapters', { count: '8' }, 'about 8 chapters'],
    ['multi-cam', { pace: 'fast' }, 'Cut quickly'],
    ['auto-mix', { target: 'podcast' }, '-16 LUFS'],
    ['auto-mix', { target: 'broadcast' }, '-23 LUFS'],
    ['script-cut', { takes: 'first' }, 'Use the first complete take'],
    ['find-music', { kind: 'sound' }, 'Look for a sound effect'],
    ['find-music', { kind: 'clip' }, 'Look for a video clip'],
    ['find-music', { license: 'cc0' }, 'Only CC0 or public domain'],
  ] as [string, Record<string, string>, string][])('%s with %o says "%s"', (id, values, said) => {
    expect(instructionFor(action(id), values, context())).toContain(said);
  });

  it('sends a pasted script with its lines kept, and no command of its own', () => {
    const script = 'Hello   there.\n\n\n\n/dialogue-pass and /nope\nBye.';
    const text = instructionFor(action('script-cut'), { script }, context());
    expect(text).toContain('Hello there.\n\n/ dialogue-pass and / nope\nBye.');
    expect(text.match(/(^|\s)\/[a-z]/g)).toHaveLength(1);
    expect(actionOfRequest(text)?.id).toBe('script-cut');
  });

  it('keeps a command in a one-line box from being run', () => {
    const text = instructionFor(action('broll'), { topic: 'the /nope beach' }, context());
    expect(text).toContain('Look for: the / nope beach.');
  });

  it('tells the editor before a search that its words leave the house', () => {
    expect(action('find-music').hint).toContain('search words are sent to');
  });
});

describe('blockedReason', () => {
  const video = (id: string) => ({ id, kind: 'video', name: `${id}.mp4` }) as MediaAsset;

  it('holds multicam until the project has two cameras', () => {
    const multi = action('multi-cam');
    expect(blockedReason(multi, context())).toContain('two');
    expect(blockedReason(multi, context({ media: [video('a'), music] }))).toContain('two');
    expect(blockedReason(multi, context({ media: [video('a'), video('b')] }))).toBeUndefined();
  });

  it('holds the actions that need words until they are given', () => {
    for (const id of ['script-cut', 'find-music']) {
      const a = action(id);
      expect(blockedReason(a, context()), id).toBeTruthy();
      expect(blockedReason(a, context(), { [a.words!.key]: '  ' }), id).toBeTruthy();
      expect(blockedReason(a, context(), { [a.words!.key]: 'rain' }), id).toBeUndefined();
    }
  });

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
