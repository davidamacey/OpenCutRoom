import { describe, expect, it } from 'vitest';
import { loginPath, safeNext } from './redirect.js';

describe('safeNext', () => {
  it('keeps a path on this server', () => {
    expect(safeNext('/p/abc?t=1')).toBe('/p/abc?t=1');
  });

  it.each([null, '', 'https://evil.example', '//evil.example', '/\\evil.example', 'p/abc'])(
    'refuses %s',
    (next) => {
      expect(safeNext(next)).toBe('/');
    }
  );

  it('never returns to the login page', () => {
    expect(safeNext('/login')).toBe('/');
    expect(safeNext('/login?next=%2F')).toBe('/');
  });
});

describe('loginPath', () => {
  it('carries the page to come back to', () => {
    expect(loginPath('/p/abc')).toBe('/login?next=%2Fp%2Fabc');
    expect(loginPath('/')).toBe('/login');
  });
});
