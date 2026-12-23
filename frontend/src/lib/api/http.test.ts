// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, apiGet, authSession, login, logout, sessionFetch } from './http.js';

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

describe('logout', () => {
  it('ends the session on the server and goes to the login page', async () => {
    const fetchMock = stub(new Response(null, { status: 204 }));
    await logout();
    expect(String(fetchMock.mock.calls[0]![0])).toMatch(/\/auth\/logout$/);
    expect(fetchMock.mock.calls[0]![1]).toMatchObject({ method: 'POST' });
    expect(assign).toHaveBeenCalledWith('/login');
  });

  it("goes on to the gate's sign-out when the server names it", async () => {
    stub(reply(200, { redirect: 'https://auth.example.org/logout' }));
    await logout();
    expect(assign).toHaveBeenCalledExactlyOnceWith('https://auth.example.org/logout');
  });

  it('stays put and says why when the server refuses', async () => {
    stub(reply(500, { error: { code: 'internal', message: 'Try again.' } }));
    await expect(logout()).rejects.toMatchObject({ message: 'Try again.' });
    expect(assign).not.toHaveBeenCalled();
  });
});

describe('authSession', () => {
  it('reads how this server is signed in to', async () => {
    stub(reply(200, { signed_in: true, mode: 'password' }));
    expect(await authSession()).toEqual({ signed_in: true, mode: 'password' });
  });
});
