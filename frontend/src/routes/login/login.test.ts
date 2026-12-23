// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import Login from './+page.svelte';

const fake = vi.hoisted(() => ({
  ApiError: class extends Error {
    status = 401;
  },
  login: vi.fn(),
}));
vi.mock('$app/state', () => ({ page: { url: new URL('http://cutroom/login') } }));
vi.mock('#lib/api/http.js', () => fake);

describe('sign in', () => {
  it('drops "Wrong password." as soon as the password changes', async () => {
    fake.login.mockRejectedValue(new fake.ApiError());
    const el = mountUi(Login as never);
    const field = el.querySelector<HTMLInputElement>('input[type="password"]')!;
    const type = (value: string) => {
      field.value = value;
      field.dispatchEvent(new Event('input', { bubbles: true }));
      flushSync();
    };
    type('nope');
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(el.textContent).toContain('Wrong password.'));
    type('nop');
    expect(el.textContent).not.toContain('Wrong password.');
    expect(field.getAttribute('aria-invalid')).toBe('false');
  });

  it('says why when another attempt is still being checked', async () => {
    const busy = Object.assign(new fake.ApiError('Wait a moment, then try again.'), {
      status: 429,
    });
    fake.login.mockRejectedValue(busy);
    const el = mountUi(Login as never);
    const field = el.querySelector<HTMLInputElement>('input[type="password"]')!;
    field.value = 'right one';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    flushSync();
    el.querySelector('form')!.dispatchEvent(new SubmitEvent('submit', { cancelable: true }));
    await vi.waitFor(() => expect(el.textContent).toContain('Wait a moment, then try again.'));
  });
});
