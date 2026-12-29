import { applyOps, type MediaClip, type Timeline } from '@scarlet/timeline';
import { describe, expect, it, vi } from 'vitest';
import { makeOps } from './compound.js';
import { compoundWaveforms, soundInside } from './compoundWaveforms.js';
import { media, timeline, track } from './testFixtures.js';
import type { WaveRequest } from './waveforms.js';

/** Each recording is as loud as its own number, except `m1`, which is loud from its second 16 on only. */
const loader = () => {
  const load = vi.fn(async ({ mediaId, from, to, points }: WaveRequest) =>
    Array.from({ length: points }, (_, i) => {
      const t = from + (i * (to - from)) / points;
      if (mediaId === 'm1') return t >= 16 ? 0.8 : 0.2;
      return mediaId === 'm2' ? 0.5 : 1;
    })
  );
  return { load };
};

/** The video with `ids` made into one compound clip, and the definition it plays. */
function made(cut: Timeline, ids: string[]) {
  const { ops, clipId } = makeOps(cut, ids);
  const next = applyOps(cut, ops);
  const clip = next.tracks.flatMap((t) => t.clips).find((c) => c.id === clipId) as MediaClip;
  return { timeline: next, clipId, id: clip.mediaId };
}

/** One column a second of the definition's first `seconds`. */
async function columns(of: { timeline: Timeline; id: string }, seconds: number) {
  const sounds = soundInside(of.timeline, of.id, (mediaId) => mediaId !== 'still');
  const peaks = await compoundWaveforms(loader(), sounds).load({
    mediaId: of.id,
    from: 0,
    to: seconds,
    points: seconds,
  });
  return peaks;
}

describe('the waveform of a compound clip', () => {
  it('puts each sound where it plays, with silence between', async () => {
    const cut = timeline([
      track('v1', 'video', [media('a', 0, 14, 18), media('b', 6, 0, 2, { mediaId: 'm2' })]),
    ]);
    expect(await columns(made(cut, ['a', 'b']), 8)).toEqual([0.2, 0.2, 0.8, 0.8, 0, 0, 0.5, 0.5]);
  });

  it('takes the loudest where sounds lie over one another', async () => {
    const cut = timeline([
      track('v1', 'video', [media('a', 0, 14, 18)]),
      track('a1', 'audio', [media('b', 0, 0, 4, { mediaId: 'm2' })]),
    ]);
    expect(await columns(made(cut, ['a', 'b']), 4)).toEqual([0.5, 0.5, 0.8, 0.8]);
  });

  it('reads a fast clip at its speed and a reversed one backwards', async () => {
    const fast = timeline([track('v1', 'video', [media('a', 0, 12, 20, { speed: 2 })])]);
    expect(await columns(made(fast, ['a']), 4)).toEqual([0.2, 0.2, 0.8, 0.8]);
    const back = timeline([track('v1', 'video', [media('a', 0, 14, 18, { reverse: true })])]);
    expect(await columns(made(back, ['a']), 4)).toEqual([0.8, 0.8, 0.2, 0.2]);
  });

  it('leaves out what is silent: a muted track, a clip turned down or off, a file without sound', async () => {
    const cut = timeline([
      track('v1', 'video', [
        media('a', 0, 16, 17, { volume: 0 }),
        media('b', 1, 16, 17, { enabled: false }),
        media('c', 2, 0, 1, { mediaId: 'still' }),
        media('d', 3, 16, 17),
      ]),
      { ...track('a1', 'audio', [media('e', 0, 0, 4, { mediaId: 'm2' })]), muted: true },
    ]);
    expect(await columns(made(cut, ['a', 'b', 'c', 'd', 'e']), 4)).toEqual([0, 0, 0, 0.8]);
  });

  it('reads a compound clip inside one, one that is faded too', async () => {
    const cut = timeline([
      track('v1', 'video', [media('a', 0, 16, 18), media('b', 2, 0, 2, { mediaId: 'm2' })]),
    ]);
    const inner = made(cut, ['a']);
    const faded = applyOps(inner.timeline, [
      { op: 'updateClip', clipId: inner.clipId, patch: { audioFadeIn: 0.5 } },
    ]);
    expect(await columns(made(faded, [inner.clipId, 'b']), 4)).toEqual([0.8, 0.8, 0.5, 0.5]);
  });
});
