import { describe, expect, it } from 'vitest';
import { safeLink, shouldPoll } from './login.js';

describe('claude sign-in', () => {
  it('polls until there is an address, then only after a code', () => {
    expect(shouldPoll({ state: 'waiting', accepts_code: true }, false)).toBe(true);
    expect(
      shouldPoll({ state: 'waiting', accepts_code: true, url: 'https://claude.ai/x' }, false)
    ).toBe(false);
    expect(
      shouldPoll({ state: 'waiting', accepts_code: true, url: 'https://claude.ai/x' }, true)
    ).toBe(true);
    expect(shouldPoll({ state: 'done', accepts_code: true }, true)).toBe(false);
    expect(shouldPoll(null, false)).toBe(false);
  });

  it('links only https addresses', () => {
    expect(safeLink('https://claude.ai/oauth')).toBe('https://claude.ai/oauth');
    expect(safeLink('javascript:alert(1)')).toBeUndefined();
    expect(safeLink('not a url')).toBeUndefined();
    expect(safeLink(undefined)).toBeUndefined();
  });
});
