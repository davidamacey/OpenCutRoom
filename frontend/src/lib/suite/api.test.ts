// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { suite } from './api.js';

const reply = (status: number, body: unknown) => new Response(JSON.stringify(body), { status });
const assign = vi.fn();

function stub(answer: () => Promise<Response>) {
  const fetchMock = vi.fn<typeof fetch>(answer);
  vi.stubGlobal('fetch', fetchMock);
  vi.stubGlobal('location', { pathname: '/open', search: '', assign, origin: 'http://cutroom' });
  return fetchMock;
}

afterEach(() => {
  vi.unstubAllGlobals();
  assign.mockClear();
});

describe('the suite routes', () => {
  it('send an expired session to the login page', async () => {
    stub(async () => reply(401, {}));
    await expect(suite.libraries()).rejects.toMatchObject({ status: 401 });
    expect(assign).toHaveBeenCalledWith('/login?next=%2Fopen');
  });

  it('give up on a server that never answers', async () => {
    const fetchMock = stub(async () => reply(200, { items: [], next_cursor: null }));
    await suite.libraries();
    await suite.pull('prj_1', { op_project: 'lib', memory_id: 'm1' });
    for (const [, init] of fetchMock.mock.calls) expect(init?.signal).toBeInstanceOf(AbortSignal);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("carry cutroom's error code and message", async () => {
    stub(async () => reply(409, { error: { code: 'op_not_configured', message: 'Not set up.' } }));
    await expect(suite.libraries()).rejects.toMatchObject({
      code: 'op_not_configured',
      message: 'Not set up.',
    });
  });
});
