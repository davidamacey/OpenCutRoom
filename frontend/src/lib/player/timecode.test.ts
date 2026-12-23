import { describe, expect, it } from 'vitest';
import { timecode, timecodeTarget } from './timecode.js';

describe('timecode', () => {
  it('writes SMPTE hours, minutes, seconds and frames', () => {
    expect(timecode(0, 30)).toBe('00:00:00:00');
    expect(timecode(65.5, 30)).toBe('00:01:05:15');
    expect(timecode(3723 + 1 / 24, 24)).toBe('01:02:03:01');
    expect(timecode(12 + 10 / 25, 25)).toBe('00:00:12:10');
  });

  it('keeps a frame boundary that floating point puts just below itself', () => {
    expect(timecode(0.1 + 0.2, 10)).toBe('00:00:00:03');
    expect(timecode(29 / 30, 30)).toBe('00:00:00:29');
  });

  it('counts drop-frame at 29.97, as the EDL does', () => {
    const ntsc = 30000 / 1001;
    expect(timecode(1799 / ntsc, ntsc)).toBe('00:00:59;29');
    expect(timecode(1800 / ntsc, ntsc)).toBe('00:01:00;02');
  });

  it('reads a bad time as zero', () => {
    expect(timecode(NaN, 30)).toBe('00:00:00:00');
    expect(timecode(-1, 30)).toBe('00:00:00:00');
  });
});

describe('timecodeTarget', () => {
  it('reads an absolute timecode from the right: frames last', () => {
    expect(timecodeTarget('00:00:12:10', 25, 0)).toBeCloseTo(12.4, 6);
    expect(timecodeTarget('1:00', 25, 3)).toBe(1);
    expect(timecodeTarget('10', 25, 3)).toBeCloseTo(0.4, 6);
    expect(timecodeTarget('1:02:03:00', 25, 0)).toBe(3723);
  });

  it('pairs digits typed without colons, as Final Cut does', () => {
    expect(timecodeTarget('1000', 25, 0)).toBe(10);
    expect(timecodeTarget('10000', 25, 0)).toBe(60);
  });

  it('moves relative to the playhead with + or -', () => {
    expect(timecodeTarget('+10', 25, 2)).toBeCloseTo(2.4, 6);
    expect(timecodeTarget('-1:00', 25, 2.4)).toBeCloseTo(1.4, 6);
    expect(timecodeTarget(' -5:00 ', 25, 2)).toBe(0);
  });

  it('carries more frames or seconds than a field holds', () => {
    expect(timecodeTarget('90', 30, 0)).toBe(3);
    expect(timecodeTarget('75:00', 30, 0)).toBe(75);
  });

  it('takes a drop-frame label back to its own frame', () => {
    const ntsc = 30000 / 1001;
    expect(timecodeTarget('00:01:00;02', ntsc, 0)).toBeCloseTo(1800 / ntsc, 6);
  });

  it('refuses what is not a timecode', () => {
    for (const text of ['', '+', 'abc', '1:x', '1:2:3:4:5', '--1', '1.5.'])
      expect(timecodeTarget(text, 25, 0), text).toBeNull();
  });
});
