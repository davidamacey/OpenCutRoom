// A mask of run lengths (`docs/design/13_mask_contract.md`, "The mask") as the outline of an SVG path.
import type { Mask } from '#lib/api/generated/types.gen.js';

/** More columns than this do not show on a monitor. */
const MOST_COLUMNS = 960;

/** The pixels inside as one path in a box from 0 to 1. A wide mask is drawn from every second, third... column. */
export function maskPath({ width, height, counts }: Mask, mostColumns = MOST_COLUMNS): string {
  const every = Math.ceil(width / mostColumns);
  const unit = (value: number, of: number) => Number((value / of).toFixed(5));
  let path = '';
  let at = 0;
  counts.forEach((count, i) => {
    const end = at + count;
    // The counts take turns, the first outside; a run goes on from the foot of one column to the top of the next.
    while (i % 2 && at < end) {
      const column = Math.floor(at / height);
      const stop = Math.min(end, (column + 1) * height);
      if (column % every === 0) {
        const [left, right] = [column, Math.min(width, column + every)];
        const [top, foot] = [at - column * height, stop - column * height];
        path += `M${unit(left, width)} ${unit(top, height)}H${unit(right, width)}V${unit(foot, height)}H${unit(left, width)}Z`;
      }
      at = stop;
    }
    at = end;
  });
  return path;
}
