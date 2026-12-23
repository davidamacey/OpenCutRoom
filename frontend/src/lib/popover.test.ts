import { describe, expect, it } from 'vitest';
import { popoverSpot } from './popover';

const viewport = { width: 1440, height: 900 };
const panel = { width: 256, height: 180 };

describe('popoverSpot', () => {
  it('opens below the trigger, lined up with its left edge, where there is room', () => {
    const trigger = { top: 100, bottom: 124, left: 400, right: 424 };
    expect(popoverSpot(trigger, panel, viewport)).toEqual({ top: 128, left: 400 });
  });

  it('opens above the trigger when below would leave the viewport', () => {
    const trigger = { top: 830, bottom: 854, left: 400, right: 424 };
    expect(popoverSpot(trigger, panel, viewport)).toEqual({ top: 830 - 4 - 180, left: 400 });
  });

  it('stays inside the viewport at the right edge and when neither side has room', () => {
    const trigger = { top: 20, bottom: 44, left: 1400, right: 1424 };
    expect(popoverSpot(trigger, panel, viewport).left).toBe(1440 - 8 - 256);
    const tall = { width: 256, height: 880 };
    const spot = popoverSpot({ top: 400, bottom: 424, left: 0, right: 24 }, tall, viewport);
    expect(spot).toEqual({ top: 900 - 8 - 880, left: 8 });
    const taller = popoverSpot(
      { top: 400, bottom: 424, left: 0, right: 24 },
      { width: 256, height: 1000 },
      viewport
    );
    expect(taller.top).toBe(8);
  });
});
