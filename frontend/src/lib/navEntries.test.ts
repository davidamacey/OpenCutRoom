import { describe, expect, it } from 'vitest';
import { currentEntry } from './navEntries';

describe('currentEntry', () => {
  it('marks Projects for the list and every project page', () => {
    expect(currentEntry('/')).toBe('/');
    expect(currentEntry('/p/abc/generate')).toBe('/');
    expect(currentEntry('/settings')).toBe('/settings');
    expect(currentEntry('/styles')).toBe('/styles');
    expect(currentEntry('/settingsx')).toBe('');
  });
});
