import { describe, expect, it, vi } from 'vitest';
import { WaveformLoader } from './waveforms';

const request = (from: number) => ({ mediaId: 'm1', from, to: from + 1, points: 10 });

describe('WaveformLoader', () => {
  it('asks once for one tile and remembers it', async () => {
    const fetch = vi.fn().mockResolvedValue({ peaks: [0.5] });
    const loader = new WaveformLoader(fetch);
    const [a, b] = await Promise.all([loader.load(request(0)), loader.load(request(0))]);
    expect([a, b]).toEqual([[0.5], [0.5]]);
    await loader.load(request(0));
    expect(fetch).toHaveBeenCalledTimes(1);
  });

  it('keeps no more requests in flight than its limit', async () => {
    let running = 0;
    let most = 0;
    const loader = new WaveformLoader(async () => {
      most = Math.max(most, ++running);
      await Promise.resolve();
      running--;
      return { peaks: [] };
    }, 2);
    await Promise.all([0, 1, 2, 3, 4].map((n) => loader.load(request(n))));
    expect(most).toBe(2);
  });

  it('asks again after a failure', async () => {
    const fetch = vi
      .fn()
      .mockRejectedValueOnce(new Error('not ready'))
      .mockResolvedValue({ peaks: [1] });
    const loader = new WaveformLoader(fetch);
    await expect(loader.load(request(0))).rejects.toThrow('not ready');
    expect(await loader.load(request(0))).toEqual([1]);
  });

  it('forgets the oldest tile past its capacity', async () => {
    const fetch = vi.fn().mockResolvedValue({ peaks: [] });
    const loader = new WaveformLoader(fetch, 4, 2);
    for (const n of [0, 1, 2]) await loader.load(request(n));
    await loader.load(request(0));
    expect(fetch).toHaveBeenCalledTimes(4);
  });
});
