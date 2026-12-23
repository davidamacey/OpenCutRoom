import { afterEach, describe, expect, it, vi } from 'vitest';
import { ensureRandomUUID } from './secureContext';

describe('randomUUID outside a secure context', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('installs a v4 randomUUID when the page is plain HTTP on the LAN and the browser hides it', () => {
    // A browser at http://<server>:5673 offers getRandomValues but not randomUUID.
    const insecure = { getRandomValues: crypto.getRandomValues.bind(crypto) } as Crypto;
    vi.stubGlobal('crypto', insecure);
    ensureRandomUUID();
    const id = insecure.randomUUID();
    expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(insecure.randomUUID()).not.toBe(id);
  });

  it("leaves the browser's own randomUUID alone", () => {
    const own = vi.fn(() => '00000000-0000-4000-8000-000000000000' as const);
    const secure = { getRandomValues: crypto.getRandomValues.bind(crypto), randomUUID: own };
    vi.stubGlobal('crypto', secure);
    ensureRandomUUID();
    expect(secure.randomUUID).toBe(own);
  });
});
