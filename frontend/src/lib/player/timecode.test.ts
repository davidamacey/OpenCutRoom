import { describe, expect, it } from 'vitest';
import { timecode } from './timecode.js';

describe('timecode', () => {
  it('counts frames after the seconds', () => {
    expect(timecode(0, 30)).toBe('0:00:00');
    expect(timecode(65.5, 30)).toBe('1:05:15');
    expect(timecode(3723 + 1 / 24, 24)).toBe('1:02:03:01');
  });

  it('keeps a frame boundary that floating point puts just below itself', () => {
    expect(timecode(0.1 + 0.2, 10)).toBe('0:00:03');
    expect(timecode(29 / 30, 30)).toBe('0:00:29');
  });

  it('reads a bad time as zero', () => {
    expect(timecode(NaN, 30)).toBe('0:00:00');
    expect(timecode(-1, 30)).toBe('0:00:00');
  });
});
