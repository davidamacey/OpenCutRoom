// @vitest-environment jsdom
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { authSession, toLogin } from '#lib/api/http.js';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/api/http.js', () => ({ authSession: vi.fn(), toLogin: vi.fn() }));

/** A socket the server refuses at once, as it does when the session has expired. */
class RefusedSocket {
  static OPEN = 1;
  readyState = 3;
  onopen: (() => void) | null = null;
  onmessage: ((m: unknown) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor() {
    queueMicrotask(() => this.onclose?.());
  }
  send() {}
  close() {}
}

// The first import compiles the module and all it imports, which on a loaded machine alone can pass a test's 5 s;
// done once here, each test's own limit measures only the behaviour.
beforeAll(async () => {
  await import('./events.svelte.js');
}, 60_000);

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('WebSocket', RefusedSocket);
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

async function failOpens(times: number) {
  // A fresh socket manager each time: the module holds one for the page.
  vi.resetModules();
  const { engineEvents } = await import('./events.svelte.js');
  engineEvents.on(() => {});
  for (let i = 0; i < times; i++) {
    await vi.runOnlyPendingTimersAsync();
  }
}

describe('EngineEvents', () => {
  it('goes to the login page when the socket keeps failing because the session expired', async () => {
    vi.mocked(authSession).mockResolvedValue({ signed_in: false, mode: 'password' });
    await failOpens(4);
    expect(authSession).toHaveBeenCalled();
    expect(toLogin).toHaveBeenCalled();
  });

  it('keeps reconnecting while the session holds', async () => {
    vi.mocked(authSession).mockResolvedValue({ signed_in: true, mode: 'password' });
    await failOpens(4);
    expect(toLogin).not.toHaveBeenCalled();
  });
});
