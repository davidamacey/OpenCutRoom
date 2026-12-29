// Where a clip's picture lies on the canvas, both ways: a click on the monitor as a place in the file's own picture (0 to
// 1, as `docs/design/13_mask_contract.md` counts), and a mark or mask there back on the canvas. The order is the
// renderer's (Scarlet's packages/render/src/graphTransform.ts): crop, flip, fit, size, turn, move.
import type { MediaClip } from '@scarlet/timeline';
import type { MaskBox } from '#lib/api/generated/types.gen.js';
import { motionKeys, poseAt, transformOf, type Pose } from '#lib/inspector/ops.js';

export interface Size {
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

/** What `matrix()` takes: x' = a x + c y + e, y' = b x + d y + f. */
export type Matrix = readonly [a: number, b: number, c: number, d: number, e: number, f: number];

export interface Placement {
  /** From the whole picture, 0 to 1, to canvas pixels. */
  matrix: Matrix;
  /** What the crop leaves of the picture. */
  shown: MaskBox;
}

/** The renderer never crops a picture to less than this share of it. */
const LEAST = 0.01;
/** How far past the edge rounding may take a point that is on it. */
const SLACK = 1e-6;

const CROPS = ['cropLeft', 'cropRight', 'cropTop', 'cropBottom'] as const;

/** Whether the crop itself changes over the clip: the renderer then cuts the fitted picture and does not fit it again. */
function cropMoves(clip: MediaClip): boolean {
  const still = transformOf(clip);
  const keys = motionKeys(clip);
  const value = (i: number, crop: (typeof CROPS)[number]) =>
    keys[i]!.transform[crop] ?? still[crop];
  return CROPS.some((crop) => keys.some((_, i) => value(i, crop) !== value(0, crop)));
}

function croppedTo(pose: Pose): MaskBox {
  const across = Math.max(LEAST, 1 - pose.cropLeft - pose.cropRight);
  const down = Math.max(LEAST, 1 - pose.cropTop - pose.cropBottom);
  return {
    x1: pose.cropLeft,
    y1: pose.cropTop,
    x2: pose.cropLeft + across,
    y2: pose.cropTop + down,
  };
}

/** `time`: seconds into the clip. `source`: the file's picture as displayed. */
export function placePicture(clip: MediaClip, time: number, source: Size, canvas: Size): Placement {
  const pose = poseAt(clip, time);
  const { flipX = false, flipY = false } = transformOf(clip);
  const moving = cropMoves(clip);
  let shown = croppedTo(pose);
  if (moving) {
    // Cut after the flip, so left is the left of what is seen.
    shown = {
      x1: flipX ? 1 - shown.x2 : shown.x1,
      y1: flipY ? 1 - shown.y2 : shown.y1,
      x2: flipX ? 1 - shown.x1 : shown.x2,
      y2: flipY ? 1 - shown.y1 : shown.y2,
    };
  }
  const fitted = moving ? { x1: 0, y1: 0, x2: 1, y2: 1 } : shown;
  const fit =
    Math.min(
      canvas.width / ((fitted.x2 - fitted.x1) * source.width),
      canvas.height / ((fitted.y2 - fitted.y1) * source.height)
    ) * pose.scale;
  const across = source.width * fit * (flipX ? -1 : 1);
  const down = source.height * fit * (flipY ? -1 : 1);
  const turn = (pose.rotation * Math.PI) / 180;
  const [cos, sin] = [Math.cos(turn), Math.sin(turn)];
  const [a, b, c, d] = [across * cos, across * sin, -down * sin, down * cos];
  // The middle of what was fitted goes to the middle of the canvas, moved by the clip's position.
  const [x, y] = [(fitted.x1 + fitted.x2) / 2, (fitted.y1 + fitted.y2) / 2];
  return {
    matrix: [
      a,
      b,
      c,
      d,
      canvas.width * (0.5 + pose.x) - a * x - c * y,
      canvas.height * (0.5 + pose.y) - b * x - d * y,
    ],
    shown,
  };
}

/** A place in the picture, 0 to 1, on the canvas. */
export function toCanvas({ matrix: [a, b, c, d, e, f] }: Placement, { x, y }: Point): Point {
  return { x: a * x + c * y + e, y: b * x + d * y + f };
}

function unplaced({ matrix: [a, b, c, d, e, f] }: Placement, at: Point): Point {
  const size = a * d - b * c;
  const [x, y] = [at.x - e, at.y - f];
  return { x: (d * x - c * y) / size, y: (a * y - b * x) / size };
}

const between = (value: number, low: number, high: number) => Math.min(high, Math.max(low, value));

/** A place on the canvas in the picture, 0 to 1; null outside what the crop leaves of it. */
export function toPicture(placement: Placement, at: Point): Point | null {
  const { x, y } = unplaced(placement, at);
  const { x1, y1, x2, y2 } = placement.shown;
  if (x < x1 - SLACK || x > x2 + SLACK || y < y1 - SLACK || y > y2 + SLACK) return null;
  return { x: between(x, x1, x2), y: between(y, y1, y2) };
}

/** The box between two places on the canvas, along the picture's own edges; null when none of the picture is in it. */
export function toPictureBox(placement: Placement, from: Point, to: Point): MaskBox | null {
  const { x1, y1, x2, y2 } = placement.shown;
  const [a, b] = [unplaced(placement, from), unplaced(placement, to)];
  const box = {
    x1: between(Math.min(a.x, b.x), x1, x2),
    y1: between(Math.min(a.y, b.y), y1, y2),
    x2: between(Math.max(a.x, b.x), x1, x2),
    y2: between(Math.max(a.y, b.y), y1, y2),
  };
  return box.x2 - box.x1 > SLACK && box.y2 - box.y1 > SLACK ? box : null;
}

/** A place in the window on the canvas, which the monitor fits whole into its own box (`object-fit: contain`). */
export function canvasPoint(
  monitor: Size & { left: number; top: number },
  canvas: Size,
  clientX: number,
  clientY: number
): Point {
  const fit = Math.min(monitor.width / canvas.width, monitor.height / canvas.height);
  return {
    x: (clientX - monitor.left - (monitor.width - canvas.width * fit) / 2) / fit,
    y: (clientY - monitor.top - (monitor.height - canvas.height * fit) / 2) / fit,
  };
}
