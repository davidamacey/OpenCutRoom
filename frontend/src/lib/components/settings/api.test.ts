// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { aiApi } from './ai/api.js';
import { settingsApi } from './api.js';

const assign = vi.fn();

afterEach(() => {
  vi.unstubAllGlobals();
  assign.mockReset();
});

describe('the settings routes', () => {
  it.each([
    ['settings', () => settingsApi.settings()],
    ['assistant', () => aiApi.assistant()],
  ])('send an expired session on %s to the login page', async (_name, call) => {
    vi.stubGlobal(
      'fetch',
      vi.fn<typeof fetch>(async () => new Response('{}', { status: 401 }))
    );
    vi.stubGlobal('location', {
      pathname: '/settings',
      search: '',
      assign,
      origin: 'http://cutroom',
    });
    await expect(call()).rejects.toMatchObject({ status: 401 });
    expect(assign).toHaveBeenCalledWith('/login?next=%2Fsettings');
  });
});
