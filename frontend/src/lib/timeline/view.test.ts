import { describe, expect, it } from 'vitest';
import {
  MAX_PPS,
  MIN_PPS,
  lanes,
  rulerStep,
  thumbnailSlots,
  ticks,
  visibleWindow,
  waveformTiles,
  zoomAround,
} from './view';
import { media, timeline, track } from './testFixtures';

describe('lanes', () => {
  it('shows captions, then video top layer first, then audio, filled up to the default set', () => {
    const tl = timeline([track('v1', 'video'), track('a1', 'audio'), track('v2', 'video')]);
    expect(lanes(tl).map((l) => [l.kind, l.name, !!l.track])).toEqual([
      ['caption', 'Captions', false],
      ['video', 'v2', true],
      ['video', 'v1', true],
      ['audio', 'a1', true],
      ['audio', 'A2', false],
    ]);
  });

  it('keeps tracks beyond the default set', () => {
    const tl = timeline([track('v1', 'video'), track('v2', 'video'), track('v3', 'video')]);
    expect(lanes(tl).filter((l) => l.kind === 'video')).toHaveLength(3);
  });
});

describe('ruler', () => {
  it('keeps labelled ticks at least 80 pixels apart', () => {
    expect(rulerStep(100)).toBe(1);
    expect(rulerStep(10)).toBe(10);
    expect(rulerStep(0.5)).toBe(300);
  });

  it('gives the ticks inside a window', () => {
    expect(ticks(2.5, 6, 2)).toEqual([4, 6]);
  });
});

describe('zoomAround', () => {
  it('keeps the time under the pointer where it is', () => {
    const next = zoomAround(100, 2, 50, 150);
    expect(next.pps).toBe(200);
    expect((next.scrollLeft + 50) / next.pps).toBeCloseTo((150 + 50) / 100);
  });

  it('stays within the zoom limits', () => {
    expect(zoomAround(100, 1e9, 0, 0).pps).toBe(MAX_PPS);
    expect(zoomAround(100, 1e-9, 0, 0).pps).toBe(MIN_PPS);
  });
});

describe('waveformTiles', () => {
  const clip = media('a', 10, 100, 700);

  it('covers only the visible part of a long clip', () => {
    const tiles = waveformTiles(clip, 100, 20, 30);
    expect(tiles.length).toBeGreaterThan(0);
    expect(tiles.length).toBeLessThan(5);
    // Every tile meets the visible source range [110, 120].
    for (const t of tiles) expect(t.to > 110 && t.from < 120).toBe(true);
  });

  it('keeps the same source tiles when the clip is trimmed', () => {
    const trimmed = media('a', 11, 101, 700);
    expect(waveformTiles(trimmed, 100, 20, 30).map((t) => t.from)).toEqual(
      waveformTiles(clip, 100, 20, 30).map((t) => t.from)
    );
  });

  it('places a tile by its source time', () => {
    const [first] = waveformTiles(clip, 100, 10, 12);
    expect(first.x).toBeCloseTo((first.from - 100) * 100);
  });

  it('asks for nothing outside the window', () => {
    expect(waveformTiles(clip, 100, 0, 5)).toEqual([]);
  });
});

describe('thumbnailSlots', () => {
  it('samples the middle of each slot in source time', () => {
    const slots = thumbnailSlots(media('a', 0, 10, 14), 100, 0, 100, 100);
    expect(slots.map((s) => [s.x, s.time])).toEqual([
      [0, 10.5],
      [100, 11.5],
      [200, 12.5],
      [300, 13.5],
    ]);
  });

  it('skips slots outside the window', () => {
    expect(thumbnailSlots(media('a', 0, 10, 14), 100, 2.5, 100, 100).map((s) => s.x)).toEqual([
      200, 300,
    ]);
  });

  it('asks for few new pictures while a trim is dragged', () => {
    const asked = new Set<number>();
    // Two seconds of head trim, a pointer move at a time: the source in point slides under four slots.
    for (let step = 0; step <= 200; step++) {
      for (const slot of thumbnailSlots(media('a', 0, 10 + step / 100, 14), 100, 0, 100, 100)) {
        asked.add(slot.time);
      }
    }
    // Half a slot apart over the source the clip showed: 10 s to 14 s, both ends included.
    expect(asked.size).toBeLessThanOrEqual(9);
  });
});

describe('visibleWindow', () => {
  it('covers the view and some room past both sides', () => {
    const { start, end } = visibleWindow(1000, 800);
    expect(start).toBeLessThanOrEqual(1000 - 300);
    expect(end).toBeGreaterThanOrEqual(1000 + 800 + 300);
  });

  it('holds still for a short scroll, so the clips are not drawn again on every pixel', () => {
    const at = visibleWindow(1030, 800);
    for (let px = 1031; px < 1050; px++) expect(visibleWindow(px, 800)).toEqual(at);
  });

  it('never starts before the timeline', () => {
    expect(visibleWindow(0, 800).start).toBe(0);
  });
});
