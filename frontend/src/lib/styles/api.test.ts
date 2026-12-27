import { describe, expect, it, vi } from 'vitest';
import { clearProjectStyle } from './api.js';
import { sessionFetch } from '#lib/api/http.js';

vi.mock('#lib/api/transport.js', () => ({ ENGINE_BASE: 'http://cutroom.test/engine' }));
vi.mock('#lib/api/http.js', () => ({
  sessionFetch: vi.fn(async () => new Response(null, { status: 200 })),
}));

describe('clearProjectStyle', () => {
  it("deletes the project's style guide on the engine's API, behind the proxy", async () => {
    await clearProjectStyle('p 1');
    expect(sessionFetch).toHaveBeenCalledWith(
      'http://cutroom.test/engine/api/projects/p%201/style-guide',
      expect.objectContaining({ method: 'DELETE' })
    );
  });
});
