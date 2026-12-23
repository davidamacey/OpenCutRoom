// Where a popover in the top layer goes beside its trigger, kept inside the viewport.

interface Box {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

interface Size {
  width: number;
  height: number;
}

const GAP = 4;
const MARGIN = 8;

/**
 * Below the trigger, lined up with its left edge; above it when below would leave the viewport and above has room;
 * else pushed back inside. JavaScript, not CSS anchor positioning, because the desktop app's WebKit lacks `position-try`.
 */
export function popoverSpot(
  trigger: Box,
  panel: Size,
  viewport: Size
): { top: number; left: number } {
  const below = trigger.bottom + GAP;
  const above = trigger.top - GAP - panel.height;
  const fitsBelow = below + panel.height <= viewport.height - MARGIN;
  const top = fitsBelow || above < MARGIN ? below : above;
  return {
    top: clamp(top, MARGIN, viewport.height - MARGIN - panel.height),
    left: clamp(trigger.left, MARGIN, viewport.width - MARGIN - panel.width),
  };
}

/** `low` wins when the range is empty: the panel's start stays on screen. */
function clamp(value: number, low: number, high: number): number {
  return Math.max(low, Math.min(value, high));
}
