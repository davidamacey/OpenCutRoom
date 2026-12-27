// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { mixLoudness } from './loudness';

const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
const ready = { state: 'ready', version: 'v1', integratedLufs: -14.2, truePeakDbtp: -1 };

describe('mixLoudness', () => {
  it('asks again while the engine is still rendering the sound', async () => {
    const send = vi
      .fn()
      .mockResolvedValueOnce(answer({ state: 'preparing', version: 'v1' }))
      .mockResolvedValueOnce(answer(ready));
    expect(await mixLoudness('p 1', 'v1', send)).toEqual({ lufs: -14.2, truePeak: -1 });
    expect(send).toHaveBeenCalledTimes(2);
    const [url, init] = send.mock.calls[0];
    expect(url).toContain('/projects/p%201/mix-loudness');
    expect(JSON.parse(init.body)).toEqual({ version: 'v1' });
  });

  it('gives up after a bounded number of asks', async () => {
    const send = vi.fn(async () => answer({ state: 'preparing' }));
    await expect(mixLoudness('p1', 'v1', send)).rejects.toThrow(/still measuring/);
    expect(send.mock.calls.length).toBeLessThanOrEqual(15);
  });

  it('says what the engine said when it refuses', async () => {
    const send = async () => answer({ error: { code: 'bad_range', message: 'No frames.' } }, 400);
    await expect(mixLoudness('p1', 'v1', send)).rejects.toThrow('No frames.');
  });
});
