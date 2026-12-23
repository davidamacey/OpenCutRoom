// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, apiGet, login, sessionFetch } from './http.js';

const reply = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });

const assign = vi.fn();

function stub(response: Response) {
  const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(response);
  vi.stubGlobal('fetch', fetchMock);
  vi.stubGlobal('location', { pathname: '/p/abc', search: '', assign, origin: 'http://cutroom' });
  return fetchMock;
}

afterEach(() => {
  vi.unstubAllGlobals();
  assign.mockClear();
});

describe('sessionFetch', () => {
  it('sends an expired session to the login page', async () => {
    stub(reply(401, {}));
    await sessionFetch('/engine/api/projects');
    expect(assign).toHaveBeenCalledWith('/login?next=%2Fp%2Fabc');
  });

  it('leaves other answers alone', async () => {
    stub(reply(403, {}));
    await sessionFetch('/engine/api/projects');
    expect(assign).not.toHaveBeenCalled();
  });
});

describe('apiGet', () => {
  it("throws cutroom's error message", async () => {
    stub(reply(404, { error: { code: 'not_found', message: 'No such folder.' } }));
    const error = await apiGet('/files').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 404, code: 'not_found', message: 'No such folder.' });
  });
});

describe('login', () => {
  it('reports a wrong password without redirecting', async () => {
    stub(reply(401, { error: { code: 'unauthorized', message: 'Wrong password.' } }));
    await expect(login('nope')).rejects.toMatchObject({ status: 401 });
    expect(assign).not.toHaveBeenCalled();
  });
});
