import { Timeline } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { media, timeline, track } from '#lib/timeline/testFixtures.js';
import { scopesAddress } from './address.js';

const cut: Timeline = timeline([track('V1', 'video', [media('a', 0, 0, 4)])]);

const address = (time: number, attempt = 0) =>
  new URL(scopesAddress('p 1', cut, 30, time, 'parade', attempt)!, 'http://x');

describe('scopesAddress', () => {
  it('names the version, the frame under the playhead and the kind', () => {
    const url = address(2.51);
    expect(url.pathname).toBe('/api/projects/p%201/scopes');
    expect(url.searchParams.get('version')).toBe(cut.version);
    expect(url.searchParams.get('t')).toBe(String(75 / 30));
    expect(url.searchParams.get('kind')).toBe('parade');
  });

  it('keeps to the cut at its end', () => {
    expect(address(4).searchParams.get('t')).toBe(String(119 / 30));
    expect(address(99).searchParams.get('t')).toBe(String(119 / 30));
  });

  it('gives a new address for another try', () => {
    expect(address(1, 1).href).not.toBe(address(1).href);
  });

  it('has none for an empty cut', () => {
    expect(scopesAddress('p', timeline([]), 30, 0, 'waveform', 0)).toBeNull();
  });
});
