// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { mountUi } from '#lib/test/mountUi.js';
import ErrorState from './ErrorState.svelte';

describe('ErrorState', () => {
  it('offers Retry for a failure that can pass', () => {
    const el = mountUi(ErrorState as never, {
      message: 'The engine did not answer.',
      onretry: vi.fn(),
    });
    expect(el.querySelector('button')?.textContent).toContain('Retry');
    expect(el.querySelector('a')).toBeNull();
  });

  it('leads back to Projects from a project that is gone, with no Retry', () => {
    const el = mountUi(ErrorState as never, {
      message: 'This project no longer exists.',
      onretry: vi.fn(),
    });
    expect(el.querySelector('a')?.getAttribute('href')).toBe('/');
    expect(el.querySelector('a')?.textContent).toContain('Projects');
    expect(el.querySelector('button')).toBeNull();
  });
});
