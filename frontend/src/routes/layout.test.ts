// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi, snip } from '#lib/test/mountUi.js';
import Layout from './+layout.svelte';
import { load } from './+layout.js';

const fake = vi.hoisted(() => ({
  page: { url: new URL('http://cutroom/') },
  authSession: vi.fn(),
  logout: vi.fn(),
}));
vi.mock('$app/state', () => ({ page: fake.page }));
vi.mock('#lib/api/http.js', () => fake);

const run = (address: string) =>
  load({
    url: new URL(address, 'http://cutroom'),
    untrack: <T>(read: () => T) => read(),
  } as never);

const signedIn = { signed_in: true, mode: 'password' };

beforeEach(() => {
  fake.authSession.mockReset();
  fake.page.url = new URL('http://cutroom/');
});

describe('the session check before a page loads its data', () => {
  it('sends a signed-out project address to sign in, and back again afterwards', async () => {
    fake.authSession.mockResolvedValue({ signed_in: false, mode: 'password' });
    await expect(run('/p/prj_1?at=3')).rejects.toMatchObject({
      status: 307,
      location: '/login?next=%2Fp%2Fprj_1%3Fat%3D3',
    });
    expect(fake.authSession).toHaveBeenCalledTimes(1);
  });

  it('lets a signed-in page load, and hands the session on', async () => {
    fake.authSession.mockResolvedValue(signedIn);
    await expect(run('/settings')).resolves.toEqual({ session: signedIn });
  });

  it('asks nothing for the sign-in page, and lets the page report a silent server', async () => {
    await expect(run('/login?next=%2F')).resolves.toEqual({ session: null });
    expect(fake.authSession).not.toHaveBeenCalled();
    fake.authSession.mockRejectedValue(new Error('no answer'));
    await expect(run('/')).resolves.toEqual({ session: null });
  });
});

describe('the app frame', () => {
  const frame = (path: string) => {
    fake.page.url = new URL(path, 'http://cutroom');
    return mountUi(Layout as never, {
      data: { session: null },
      children: snip('<p>page</p>'),
    });
  };

  it('shows no navigation on the sign-in page', () => {
    expect(frame('/login').querySelector('nav')).toBeNull();
    expect(frame('/settings').querySelector('nav')).not.toBeNull();
  });

  it('takes the loading line away once the app is up', () => {
    document.body.innerHTML = '<p id="boot" role="status">Loading</p>';
    frame('/');
    expect(document.getElementById('boot')).toBeNull();
  });
});
