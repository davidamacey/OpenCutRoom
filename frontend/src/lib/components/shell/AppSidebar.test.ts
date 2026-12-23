// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import AppSidebar from './AppSidebar.svelte';

const fake = vi.hoisted(() => ({
  authSession: vi.fn(),
  logout: vi.fn(),
}));
vi.mock('$app/state', () => ({ page: { url: new URL('http://cutroom/settings') } }));
vi.mock('#lib/api/http.js', () => fake);

const signOut = (el: HTMLElement) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Sign out');

beforeEach(() => {
  fake.authSession.mockReset();
  fake.logout.mockReset().mockResolvedValue(undefined);
});

describe('AppSidebar', () => {
  it('signs out of a password session through the server', async () => {
    fake.authSession.mockResolvedValue({ signed_in: true, mode: 'password' });
    const el = mountUi(AppSidebar as never);
    await vi.waitFor(() => expect(signOut(el)).toBeDefined());
    signOut(el)!.click();
    expect(fake.logout).toHaveBeenCalledTimes(1);
  });

  it('offers no sign out in the desktop app, which opens signed in', async () => {
    fake.authSession.mockResolvedValue({ signed_in: true, mode: 'desktop' });
    const el = mountUi(AppSidebar as never);
    await vi.waitFor(() => expect(fake.authSession).toHaveBeenCalled());
    await Promise.resolve();
    expect(signOut(el)).toBeUndefined();
  });
});
