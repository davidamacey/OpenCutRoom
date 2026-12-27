// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { timeline } from '#lib/timeline/testFixtures.js';
import { PLATFORMS, platformOf, setUpFor, type PlatformEngine } from './platforms.js';

const settings = (aspect: string, width: number, height: number) => ({
  aspect,
  width,
  height,
  fps: 30,
});
const wide = settings('16:9', 1920, 1080);
const tall = settings('9:16', 1080, 1920);

const branch = (name: string, of: object, head: string | null = `${name}-head`) => ({
  name,
  head,
  settings: of,
});

/** An engine whose open mix is `open`, with these mixes; `effects` is the open timeline's master sound. */
function engine(
  open: string,
  mixes: ReturnType<typeof branch>[],
  effects: object[] = [],
  save: object = {}
) {
  let current = open;
  const calls: unknown[][] = [];
  const of = () => mixes.find((m) => m.name === current)!;
  return {
    calls,
    workspace: vi.fn(async () => ({
      project: { id: 'p', branch: current, head: of().head, settings: of().settings },
      timeline: { ...timeline([]), version: of().head, audioEffects: effects },
    })),
    branches: vi.fn(async () => ({ branches: mixes })),
    switchBranch: vi.fn(async (...args: unknown[]) => {
      calls.push(['switch', args[1], args[5]]);
      current = args[1] as string;
      if (!mixes.some((m) => m.name === current)) mixes.push(branch(current, tall));
      return {};
    }),
    updateBranch: vi.fn(async (_: string, name: string, body: object) => {
      calls.push(['size', name, body]);
      return {};
    }),
    proposeChangeSummary: vi.fn(async (_: string, body: object) => {
      calls.push(['save', body]);
      return save;
    }),
  };
}

const run = (fake: ReturnType<typeof engine>, id: string) =>
  setUpFor(fake as unknown as PlatformEngine, 'p', platformOf(id));

describe('platform presets', () => {
  it('gives each platform a shape, a size of that shape, a loudness and its page', () => {
    expect(PLATFORMS.map((p) => p.label)).toEqual(['YouTube', 'Shorts', 'Reels', 'TikTok']);
    for (const { shape, width, height, lufs, source } of PLATFORMS) {
      const [w, h] = shape.split(':').map(Number);
      expect(width / height).toBeCloseTo(w! / h!);
      expect(lufs).toBe(-14);
      expect(source).toMatch(/^https:\/\/(support\.google|help\.instagram|ads\.tiktok)\.com\//);
    }
  });

  it('makes a mix of the shape when there is none, and sets its loudness', async () => {
    const fake = engine('main', [branch('main', wide)]);

    await expect(run(fake, 'shorts')).resolves.toBe('9:16');

    expect(fake.calls[0]).toEqual(['switch', '9:16', { aspect: '9:16' }]);
    expect(fake.calls[1]).toEqual([
      'save',
      expect.objectContaining({
        fromVersion: '9:16-head',
        ops: [
          {
            op: 'setTimeline',
            patch: { audioEffects: [expect.objectContaining({ params: { i: -14 } })] },
          },
        ],
      }),
    ]);
    expect(fake.calls).toHaveLength(2);
  });

  it('opens the mix that has the shape, and brings it to the size', async () => {
    const small = branch('Teaser', settings('9:16', 720, 1280));
    const fake = engine('main', [branch('main', wide), small]);

    await expect(run(fake, 'reels')).resolves.toBe('Teaser');

    expect(fake.calls[0]).toEqual(['switch', 'Teaser', undefined]);
    expect(fake.calls[1]).toEqual(['size', 'Teaser', { settings: { width: 1080, height: 1920 } }]);
  });

  it('changes nothing on a mix that is already set', async () => {
    const loud = [{ type: 'loudnorm', params: { i: -14 }, enabled: true }];
    const fake = engine('main', [branch('main', wide)], loud);

    await expect(run(fake, 'youtube')).resolves.toBe('main');

    expect(fake.calls).toEqual([]);
  });

  it('says why when the engine refuses the loudness', async () => {
    const fake = engine('main', [branch('main', wide)], [], {
      notApplied: { reason: 'The video changed.' },
    });

    await expect(run(fake, 'youtube')).rejects.toThrow('The video changed.');
  });
});
