import { describe, expect, it } from 'vitest';
import { formatBytes, formatTime, formatTimestamp, parseTimestamp, plural } from './format';

describe('formatTime', () => {
  it('shows minutes and seconds, and hours only from one hour', () => {
    expect(formatTime(0)).toBe('0:00');
    expect(formatTime(65.9)).toBe('1:05');
    expect(formatTime(3723)).toBe('1:02:03');
    expect(formatTime(Number.NaN)).toBe('0:00');
  });
});

describe('label timestamps', () => {
  it('keeps milliseconds and reads back what it wrote', () => {
    expect(formatTimestamp(83.4567)).toBe('1:23.457');
    expect(formatTimestamp(59.9999)).toBe('1:00.000');
    expect(parseTimestamp('1:23.457')).toBe(83.457);
    expect(parseTimestamp(' 12.5 ')).toBe(12.5);
    expect(parseTimestamp('1:02:03')).toBe(3723);
  });

  it('rejects anything that is not a time', () => {
    for (const bad of ['', 'abc', '-1', '1:2:3:4', '1:', '1,5']) {
      expect(parseTimestamp(bad), bad).toBeNull();
    }
  });
});

describe('sizes and counts', () => {
  it('uses decimal units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(999)).toBe('999 B');
    expect(formatBytes(1500)).toBe('1.5 KB');
    expect(formatBytes(2_300_000_000)).toBe('2.3 GB');
  });

  it('pluralises by count', () => {
    expect(plural(1, 'recording')).toBe('1 recording');
    expect(plural(3, 'recording')).toBe('3 recordings');
  });
});
