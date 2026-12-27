import { applyOps, clipEnd, type Timeline } from '@scarlet/timeline';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { TimelineController } from './controller.svelte';
import { readShotCuts, shotSplitOps, splitAtShotChanges } from './shotCuts';
import { FPS, media, timeline, track } from './testFixtures';
import { toast } from '#lib/stores/toast.svelte.js';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/stores/toast.svelte.js', () => ({
  toast: { error: vi.fn(), success: vi.fn(), info: vi.fn() },
}));

beforeEach(() => vi.clearAllMocks());

const pieces = (tl: Timeline, id: string) =>
  tl.tracks
    .find((t) => t.id === id)!
    .clips.map((c) => [c.timelineIn, clipEnd(c)].map((n) => Math.round(n * 1000) / 1000));

describe('shotSplitOps', () => {
  it('cuts where the trimmed, sped-up clip plays each shot change, in one edit', () => {
    const tl = timeline([track('v1', 'video', [media('a', 2, 10, 18, { speed: 2 })])]);
    const ops = shotSplitOps(tl, 'a', [16, 9, 12, 18], FPS, ['a']);
    expect(pieces(applyOps(tl, ops), 'v1')).toEqual([
      [2, 3],
      [3, 5],
      [5, 6],
    ]);
  });

  it('puts a cut on the first frame that shows the new shot', () => {
    const tl = timeline([track('v1', 'video', [media('a', 0, 0, 4)])]);
    const [op] = shotSplitOps(tl, 'a', [1.01], FPS, ['a']);
    expect(op).toMatchObject({ op: 'splitClip', at: 31 / FPS });
  });

  it('splits linked sound with its picture, unless it was left out', () => {
    const tl = timeline([
      track('v1', 'video', [media('a', 0, 0, 4, { link: 'L' })]),
      track('a1', 'audio', [media('s', 0, 0, 4, { link: 'L' })]),
    ]);
    const both = applyOps(tl, shotSplitOps(tl, 'a', [1, 2], FPS, ['a', 's']));
    expect(pieces(both, 'a1')).toHaveLength(3);
    const alone = applyOps(tl, shotSplitOps(tl, 'a', [1, 2], FPS, ['a']));
    expect(pieces(alone, 'v1')).toHaveLength(3);
    expect(pieces(alone, 'a1')).toHaveLength(1);
  });

  it('has nothing to cut in a freeze frame or outside the clip', () => {
    const tl = timeline([
      track('v1', 'video', [media('a', 0, 0, 4, { freezeFrame: true }), media('b', 5, 5, 8)]),
    ]);
    expect(shotSplitOps(tl, 'a', [1], FPS, ['a'])).toEqual([]);
    expect(shotSplitOps(tl, 'b', [1, 5, 8], FPS, ['b'])).toEqual([]);
  });
});

const answer = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

describe('readShotCuts', () => {
  it('asks until the range is read, taking the exact time of each cut', async () => {
    const fetcher = vi
      .fn()
      .mockResolvedValueOnce(answer({ cuts: [], done: false, readSeconds: 2 }))
      .mockResolvedValueOnce(answer({ cuts: [{ at: 1.001, exactAt: 1.000999 }], done: true }));
    await expect(readShotCuts('p 1', 'm1', { from: 0, to: 4 }, fetcher)).resolves.toEqual([
      1.000999,
    ]);
    expect(fetcher).toHaveBeenCalledTimes(2);
    expect(fetcher.mock.calls[0][0]).toBe(
      'http://cutroom.test/engine/api/projects/p%201/media/m1/picture-cuts?from=0&to=4&wait=30'
    );
  });

  it("gives the engine's reason for a refusal or a reading that stopped", async () => {
    const refused = vi.fn().mockResolvedValue(answer({ error: { message: 'No picture.' } }, 400));
    await expect(readShotCuts('p', 'm', { from: 0, to: 1 }, refused)).rejects.toThrow(
      'No picture.'
    );
    const stopped = vi.fn().mockResolvedValue(answer({ cuts: [], done: false, error: 'broken' }));
    await expect(readShotCuts('p', 'm', { from: 0, to: 1 }, stopped)).rejects.toThrow('broken');
  });

  it('gives up on a reading that never finishes', async () => {
    const fetcher = vi.fn().mockImplementation(async () => answer({ cuts: [], done: false }));
    await expect(readShotCuts('p', 'm', { from: 0, to: 1 }, fetcher)).rejects.toThrow('too long');
    expect(fetcher.mock.calls.length).toBeLessThanOrEqual(40);
  });
});

describe('splitAtShotChanges', () => {
  const setup = (locked = false) => {
    const tl = timeline([
      { ...track('v1', 'video', [media('a', 0, 0, 4)]), locked: locked || undefined },
    ]);
    const commit = vi.fn().mockResolvedValue(true);
    const controller = {
      base: tl,
      fps: FPS,
      linking: true,
      commit,
      session: { projectId: 'p1', project: { branch: 'main' } },
    } as unknown as TimelineController;
    return { controller, commit };
  };
  const cuts = (at: number[]) =>
    vi.fn().mockResolvedValue(answer({ cuts: at.map((t) => ({ at: t })), done: true }));

  it('saves the splits as one edit', async () => {
    const { controller, commit } = setup();
    await splitAtShotChanges(controller, 'a', cuts([1, 2]));
    expect(commit).toHaveBeenCalledTimes(1);
    expect(commit.mock.calls[0][0]).toHaveLength(2);
    expect(commit.mock.calls[0][1]).toBe('Split at shot changes');
  });

  it('says when there is none, and reads nothing for a locked track', async () => {
    const none = setup();
    await splitAtShotChanges(none.controller, 'a', cuts([]));
    expect(toast.info).toHaveBeenCalledWith('No shot change was found in this clip.');
    expect(none.commit).not.toHaveBeenCalled();
    const locked = setup(true);
    const fetcher = cuts([1]);
    await splitAtShotChanges(locked.controller, 'a', fetcher);
    expect(fetcher).not.toHaveBeenCalled();
  });
});
