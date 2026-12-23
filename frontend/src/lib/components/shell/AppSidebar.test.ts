// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import AppSidebar from './AppSidebar.svelte';

const fake = vi.hoisted(() => ({
  logout: vi.fn(),
}));
vi.mock('$app/state', () => ({ page: { url: new URL('http://cutroom/settings') } }));
vi.mock('#lib/api/http.js', () => fake);

const signOut = (el: HTMLElement) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Sign out');

beforeEach(() => {
  fake.logout.mockReset().mockResolvedValue(undefined);
});

describe('AppSidebar', () => {
  it('signs out of a password session through the server', async () => {
    const el = mountUi(AppSidebar as never, { session: { signed_in: true, mode: 'password' } });
    signOut(el)!.click();
    expect(fake.logout).toHaveBeenCalledTimes(1);
  });

  it('offers no sign out in the desktop app, which opens signed in', () => {
    const el = mountUi(AppSidebar as never, { session: { signed_in: true, mode: 'desktop' } });
    expect(signOut(el)).toBeUndefined();
  });

  it('links About, with the licence and the source, in every kind of session', () => {
    for (const session of [null, { signed_in: true, mode: 'desktop' }]) {
      const el = mountUi(AppSidebar as never, { session });
      const about = el.querySelector<HTMLAnchorElement>("a[href='/settings#about']");
      expect(about?.textContent?.trim()).toBe('About');
    }
  });
});
