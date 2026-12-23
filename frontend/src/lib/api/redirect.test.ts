// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { loginPath, safeNext } from './redirect.js';

/** `next` as the login page reads it from its own address. */
const query = (encoded: string) => new URLSearchParams(`next=${encoded}`).get('next');
/** Where `window.location.assign` would take the browser. */
const lands = (next: string | null) => new URL(safeNext(next), window.location.href);

describe('safeNext', () => {
  it('keeps a path on this server', () => {
    expect(safeNext('/p/abc?t=1')).toBe('/p/abc?t=1');
    expect(safeNext('/editor/x?y=1#z')).toBe('/editor/x?y=1#z');
  });

  it.each([null, '', 'https://evil.example', '//evil.example', '/\\evil.example', 'p/abc'])(
    'refuses %s',
    (next) => {
      expect(safeNext(next)).toBe('/');
    }
  );

  // The URL parser drops tab, CR and LF and reads `\` as `/`, so each of these names another host.
  it.each([
    ['a tab', '/\t/evil.example'],
    ['a newline', '/\n/evil.example'],
    ['a carriage return', '/\r/evil.example'],
    ['a backslash', '\\/evil.example'],
    ['two backslashes', '\\\\evil.example'],
    ['two slashes', '//evil.example'],
    ['a slash and a backslash', '/\\evil.example'],
    ['a dot segment before two slashes', '/.//evil.example'],
    ['a parent segment before two slashes', '/a/..//evil.example'],
    ['an encoded dot segment', '/%2e//evil.example'],
    ['a leading space', ' //evil.example'],
    ['a script address', 'javascript:alert(1)'],
    ['a script address split by a tab', 'java\tscript:alert(1)'],
  ])('stays on this server with %s', (_, next) => {
    expect(safeNext(next)).toBe('/');
  });

  it.each([
    '%2F%09%2Fevil.example',
    '%2F%0A%2Fevil.example',
    '%2F%0D%2Fevil.example',
    '%2F%5Cevil.example',
    '%2F%2Fevil.example',
    'javascript%3Aalert(1)',
  ])('stays on this server with the query value %s', (encoded) => {
    expect(safeNext(query(encoded))).toBe('/');
  });

  // Decoded once by the query, these are still encoded: they are only a path on this server.
  it.each(['%252F%252Fevil.example', '/%2509/evil.example', '/%255Cevil.example'])(
    'does not decode %s a second time',
    (encoded) => {
      expect(lands(query(encoded)).origin).toBe(window.location.origin);
    }
  );

  it('never returns to the login page', () => {
    expect(safeNext('/login')).toBe('/');
    expect(safeNext('/login?next=%2F')).toBe('/');
    expect(safeNext('/login#top')).toBe('/');
    expect(safeNext('/a/../login')).toBe('/');
  });
});

describe('loginPath', () => {
  it('carries the page to come back to', () => {
    expect(loginPath('/p/abc')).toBe('/login?next=%2Fp%2Fabc');
    expect(loginPath('/')).toBe('/login');
  });
});
