// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cancelJob } from './api.js';

afterEach(() => vi.unstubAllGlobals());

describe('the generation routes', () => {
  it('say in words that the server did not answer', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>().mockRejectedValue(new TypeError('Failed to fetch'))
    );
    await expect(cancelJob('j1')).rejects.toMatchObject({
      status: 0,
      message: 'The server did not answer.',
    });
  });
});
