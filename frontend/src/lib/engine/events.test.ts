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
    queueMicrotask(() => (this.readyState === 1 ? this.onopen?.() : this.onclose?.()));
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

/** Opens at once, and says when it is closed. */
class OpenSocket extends RefusedSocket {
  static made: OpenSocket[] = [];
  readyState = 1;
  closed = false;
  constructor() {
    super();
    OpenSocket.made.push(this);
    this.close = () => {
      this.closed = true;
      queueMicrotask(() => this.onclose?.());
    };
  }
}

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

  it('stays closed while paused, and connects again on resume', async () => {
    OpenSocket.made = [];
    vi.stubGlobal('WebSocket', OpenSocket);
    vi.resetModules();
    const { engineEvents } = await import('./events.svelte.js');
    engineEvents.on(() => {});
    await vi.runOnlyPendingTimersAsync();
    expect(engineEvents.connected).toBe(true);

    engineEvents.pause();
    engineEvents.subscribe('prj_1');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(OpenSocket.made.map((s) => s.closed)).toEqual([true]);
    expect(engineEvents.connected).toBe(false);

    engineEvents.resume();
    await vi.runOnlyPendingTimersAsync();
    expect(OpenSocket.made).toHaveLength(2);
    expect(engineEvents.connected).toBe(true);
  });
});
