// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const reply = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });

const assign = vi.fn();
const reload = vi.fn();

// A sign-out lasts until the page is left, so each test gets the module as a newly opened page has it.
let http: typeof import('./http.js');
beforeEach(async () => {
  vi.resetModules();
  http = await import('./http.js');
}, 60_000);

function stub(response: Response) {
  const fetchMock = vi.fn<typeof fetch>().mockResolvedValue(response);
  vi.stubGlobal('fetch', fetchMock);
  vi.stubGlobal('location', {
    pathname: '/p/abc',
    search: '',
    assign,
    reload,
    origin: 'http://cutroom',
  });
  return fetchMock;
}

afterEach(() => {
  vi.unstubAllGlobals();
  assign.mockClear();
  reload.mockClear();
});

describe('sessionFetch', () => {
  it('sends an expired session to the login page', async () => {
    stub(reply(401, {}));
    await http.sessionFetch('/engine/api/projects');
    expect(assign).toHaveBeenCalledWith('/login?next=%2Fp%2Fabc');
  });

  it('leaves other answers alone', async () => {
    stub(reply(403, {}));
    await http.sessionFetch('/engine/api/projects');
    expect(assign).not.toHaveBeenCalled();
  });
});

describe('apiGet', () => {
  it("throws cutroom's error message", async () => {
    stub(reply(404, { error: { code: 'not_found', message: 'No such folder.' } }));
    const error = await http.apiGet('/files').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(http.ApiError);
    expect(error).toMatchObject({ status: 404, code: 'not_found', message: 'No such folder.' });
  });
});

/** An answer whose status has arrived and whose end has not. */
function unfinished(status: number, text = '') {
  const response = new Response(status === 204 ? null : text, { status });
  let finish!: () => void;
  const end = new Promise<void>((resolve) => (finish = resolve));
  vi.spyOn(response, 'text').mockImplementation(() => end.then(() => text));
  vi.spyOn(response, 'json').mockImplementation(() => end.then(() => JSON.parse(text) as unknown));
  return { response, finish };
}

/** Lets everything that is not waiting for the answer run. */
const settle = () => new Promise((resolve) => setTimeout(resolve));

describe('login', () => {
  it('is done only when the answer has ended, so leaving the page cannot cut it off', async () => {
    const { response, finish } = unfinished(204);
    stub(response);
    const done = vi.fn();
    const signedIn = http.login('right').then(done);
    await settle();
    expect(done).not.toHaveBeenCalled();
    finish();
    await signedIn;
    expect(done).toHaveBeenCalled();
  });

  it('reports a wrong password without redirecting', async () => {
    stub(reply(401, { error: { code: 'unauthorized', message: 'Wrong password.' } }));
    await expect(http.login('nope')).rejects.toMatchObject({ status: 401 });
    expect(assign).not.toHaveBeenCalled();
  });
});

describe('logout', () => {
  it('ends the session on the server and goes to the login page', async () => {
    const fetchMock = stub(new Response(null, { status: 204 }));
    await http.logout();
    expect(String(fetchMock.mock.calls[0]![0])).toMatch(/\/auth\/logout$/);
    expect(fetchMock.mock.calls[0]![1]).toMatchObject({ method: 'POST' });
    expect(assign).toHaveBeenCalledWith('/login');
  });

  it("goes on to the gate's sign-out when the server names it", async () => {
    stub(reply(200, { redirect: 'https://auth.example.org/logout' }));
    await http.logout();
    expect(assign).toHaveBeenCalledExactlyOnceWith('https://auth.example.org/logout');
  });

  it('stays put and says why when the server refuses', async () => {
    stub(reply(500, { error: { code: 'internal', message: 'Try again.' } }));
    await expect(http.logout()).rejects.toMatchObject({ message: 'Try again.' });
    expect(assign).not.toHaveBeenCalled();
  });

  it('leaves only when the answer has ended', async () => {
    const { response, finish } = unfinished(204);
    stub(response);
    const signedOut = http.logout();
    await settle();
    expect(assign).not.toHaveBeenCalled();
    finish();
    await signedOut;
    expect(assign).toHaveBeenCalledExactlyOnceWith('/login');
  });

  it("goes only to the gate's sign-out when another request is refused meanwhile", async () => {
    const fetchMock = stub(reply(401, {}));
    let answer!: (response: Response) => void;
    fetchMock.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)));
    const signedOut = http.logout();
    await http.sessionFetch('/engine/api/projects');
    expect(assign).not.toHaveBeenCalled();
    answer(reply(200, { redirect: 'https://auth.example.org/logout' }));
    await signedOut;
    await http.sessionFetch('/engine/api/projects');
    expect(assign).toHaveBeenCalledExactlyOnceWith('https://auth.example.org/logout');
  });

  it.each([
    ['is refused', () => Promise.resolve(reply(500, {}))],
    ['gets no answer', () => Promise.reject(new TypeError('Failed to fetch'))],
  ])('lets an expired session go to the login page again when it %s', async (_, outcome) => {
    const fetchMock = stub(reply(401, {}));
    fetchMock.mockImplementationOnce(outcome);
    await expect(http.logout()).rejects.toThrow();
    await http.sessionFetch('/engine/api/projects');
    expect(assign).toHaveBeenCalledExactlyOnceWith('/login?next=%2Fp%2Fabc');
  });

  it('loads the page anew when Back brings it out of the back/forward cache', async () => {
    stub(new Response(null, { status: 204 }));
    await http.logout();
    window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: false }));
    expect(reload).not.toHaveBeenCalled();
    window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
    expect(reload).toHaveBeenCalled();
  });
});

describe('authSession', () => {
  it('reads how this server is signed in to', async () => {
    stub(reply(200, { signed_in: true, mode: 'password' }));
    expect(await http.authSession()).toEqual({ signed_in: true, mode: 'password' });
  });
});
