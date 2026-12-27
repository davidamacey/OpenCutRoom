// The phone formats' guides, and which captions leave them.
import { describe, expect, it } from 'vitest';
import { caption, timeline, track } from '#lib/timeline/testFixtures.js';
import { captionBox, captionsOutside, guideFrame, leaves, safeRect } from './safeZones';

/** Every character half as wide as the type is high. */
const measure = (text: string, font: { sizePx: number }) => text.length * font.sizePx * 0.5;

describe('the guides', () => {
  it('are the largest frame of their shape in the middle of the picture', () => {
    expect(guideFrame('9:16', 1920, 1080)).toEqual({
      x: 656.25,
      y: 0,
      width: 607.5,
      height: 1080,
    });
    expect(guideFrame('1:1', 1080, 1920)).toEqual({ x: 0, y: 420, width: 1080, height: 1080 });
    expect(guideFrame('4:5', 1080, 1350)).toEqual({ x: 0, y: 0, width: 1080, height: 1350 });
  });

  it('keep clear what a phone app covers in 9:16, and a margin in the others', () => {
    const zone = safeRect('9:16', 1000, 1000 * (16 / 9));
    expect(zone.x).toBeCloseTo(60);
    expect(zone.width).toBeCloseTo(880);
    expect(zone.y).toBeCloseTo(0.14 * (16000 / 9));
    expect(zone.y + zone.height).toBeCloseTo(0.65 * (16000 / 9));
    const square = safeRect('1:1', 1000, 1000);
    expect(square.x).toBeCloseTo(50);
    expect(square.width).toBeCloseTo(900);
  });
});

describe('captions against a guide', () => {
  const W = 1080;
  const H = 1920;
  const cut = (...clips: ReturnType<typeof caption>[]) => timeline([track('c1', 'caption', clips)]);

  it('flags the default low caption in 9:16 and not one in the middle', () => {
    const low = caption('low', 0, 2, 'hello');
    const mid = { ...caption('mid', 2, 4, 'hello'), style: { y: 0.5 } };
    const tl = cut(low, mid as never);
    const found = captionsOutside(tl, safeRect('9:16', W, H), W, H, measure);
    expect(found.map((f) => f.clip.id)).toEqual(['low']);
  });

  it('flags a line wider than the zone', () => {
    const wide = { ...caption('w', 0, 2, 'x'.repeat(40)), style: { y: 0.5 } };
    const tl = timeline([track('c1', 'caption', [wide as never])]);
    const found = captionsOutside(tl, safeRect('9:16', 1920, 1080), 1920, 1080, measure);
    expect(found.map((f) => f.clip.id)).toEqual(['w']);
  });

  it('takes the track and video style into account, and skips what is not shown', () => {
    const tl = cut(caption('a', 0, 2, 'hi'), { ...caption('off', 2, 3, 'hi'), enabled: false });
    tl.captionStyle = { y: 0.5 };
    const zone = safeRect('9:16', W, H);
    expect(captionsOutside(tl, zone, W, H, measure)).toEqual([]);
    tl.tracks[0].captionStyle = { y: 0.95 };
    expect(captionsOutside(tl, zone, W, H, measure).map((f) => f.clip.id)).toEqual(['a']);
    tl.tracks[0].hidden = true;
    expect(captionsOutside(tl, zone, W, H, measure)).toEqual([]);
  });

  it('wraps a long caption inside its own width', () => {
    const style = { fontSize: 0.05, y: 0.5, maxWidth: 0.5, align: 'left' as const };
    const one = captionBox('word', style, W, H, measure);
    const many = captionBox('word '.repeat(30), style, W, H, measure);
    expect(many.width).toBeLessThanOrEqual(W * 0.5);
    expect(many.height).toBeGreaterThan(one.height * 2);
    expect(many.x).toBeCloseTo(W * 0.25);
    expect(leaves(one, { x: 0, y: 0, width: W, height: H })).toBe(false);
  });
});
