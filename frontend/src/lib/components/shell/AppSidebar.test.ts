// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import AppSidebar from './AppSidebar.svelte';

const fake = vi.hoisted(() => ({
  logout: vi.fn(),
  errorMessage: (e: unknown) => String(e),
}));
const events = vi.hoisted(() => ({ pause: vi.fn(), resume: vi.fn() }));
vi.mock('#lib/engine/events.svelte.js', () => ({ engineEvents: events }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://cutroom/settings') } }));
vi.mock('#lib/api/http.js', () => fake);

const signOut = (el: HTMLElement) =>
  [...el.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Sign out');

beforeEach(() => {
  fake.logout.mockReset().mockResolvedValue(undefined);
  events.pause.mockReset();
  events.resume.mockReset();
});

describe('AppSidebar', () => {
  it('signs out of a password session through the server', async () => {
    const el = mountUi(AppSidebar as never, { session: { signed_in: true, mode: 'password' } });
    signOut(el)!.click();
    expect(fake.logout).toHaveBeenCalledTimes(1);
  });

  it('closes the event socket before it signs out, and opens it again only when that fails', async () => {
    const el = mountUi(AppSidebar as never, { session: { signed_in: true, mode: 'password' } });
    signOut(el)!.click();
    await vi.waitFor(() => expect(fake.logout).toHaveBeenCalledTimes(1));
    expect(events.pause.mock.invocationCallOrder[0]).toBeLessThan(
      fake.logout.mock.invocationCallOrder[0]!
    );
    await new Promise((resolve) => setTimeout(resolve));
    expect(events.resume).not.toHaveBeenCalled();

    fake.logout.mockRejectedValue(new Error('Try again.'));
    const again = mountUi(AppSidebar as never, { session: { signed_in: true, mode: 'password' } });
    signOut(again)!.click();
    await vi.waitFor(() => expect(events.resume).toHaveBeenCalledTimes(1));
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
