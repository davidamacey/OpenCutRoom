import { describe, expect, it } from 'vitest';
import type { MediaClip } from '@scarlet/timeline';
import { FPS, media } from '#lib/timeline/testFixtures.js';
import { covered, fileRange, momentAt } from './time';

/** Second 10 to 14 of the file, at second 4 of the timeline. */
const clip = (extra: Partial<MediaClip> = {}) => media('a', 4, 10, 14, extra);

describe('the frame under the playhead, on the file’s clock', () => {
  it('is a moment into the frame, in whole microseconds', () => {
    expect(momentAt(clip(), 5 + 0.4 / FPS, FPS)).toEqual({
      local: 1,
      source: 11.001,
      timeUs: 11_001_000,
    });
  });

  it('follows the clip’s speed, and stops at the frame a freeze holds', () => {
    expect(momentAt(clip({ speed: 2 }), 5, FPS)!.timeUs).toBe(12_002_000);
    expect(momentAt(clip({ freezeFrame: true }), 6, FPS)!.timeUs).toBe(10_001_000);
  });

  it('is, in reverse, the frame that ends where the clip starts', () => {
    expect(momentAt(clip({ reverse: true }), 4, FPS)!.timeUs).toBe(13_999_000);
  });

  it('is none off the clip', () => {
    expect(momentAt(clip(), 3.9, FPS)).toBeNull();
    expect(momentAt(clip(), 8, FPS)).toBeNull();
  });
});

describe('the part of the file to follow through', () => {
  it('is what the clip plays, or what it plays in the marked range', () => {
    expect(fileRange(clip())).toEqual({ start_us: 10_000_000, end_us: 14_000_000 });
    expect(fileRange(clip(), { start: 5, end: 100 })).toEqual({
      start_us: 11_000_000,
      end_us: 14_000_000,
    });
    expect(fileRange(clip({ reverse: true }), { start: 4, end: 5 })).toEqual({
      start_us: 13_000_000,
      end_us: 14_000_000,
    });
    expect(fileRange(clip(), { start: 0, end: 4 })).toBeNull();
  });
});

describe('the part of the clip a mask covers', () => {
  it('is the whole when it is a frame off at most', () => {
    expect(covered(clip(), 10.01, 3.98, FPS).whole).toBe(true);
    expect(covered(clip({ freezeFrame: true }), 10, 1, FPS).whole).toBe(true);
  });

  it('is on the other side in reverse', () => {
    expect(covered(clip(), 10, 1, FPS)).toEqual({ from: 0, to: 0.25, whole: false });
    expect(covered(clip({ reverse: true }), 10, 1, FPS)).toEqual({
      from: 0.75,
      to: 1,
      whole: false,
    });
  });
});
