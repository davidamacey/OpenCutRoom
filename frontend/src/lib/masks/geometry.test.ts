import { describe, expect, it } from 'vitest';
import type { MediaClip, Transform } from '@scarlet/timeline';
import { transformOf } from '#lib/inspector/ops.js';
import { media } from '#lib/timeline/testFixtures.js';
import {
  canvasPoint,
  placePicture,
  toCanvas,
  toPicture,
  toPictureBox,
  type Point,
  type Size,
} from './geometry';

const WIDE: Size = { width: 1920, height: 1080 };
const PHONE: Size = { width: 1080, height: 1920 };

const placed = (transform: Partial<Transform>, canvas = WIDE, extra: Partial<MediaClip> = {}) =>
  placePicture(
    media('a', 0, 0, 10, { transform: transform as Transform, ...extra }),
    0,
    WIDE,
    canvas
  );

const near = (point: Point | null, x: number, y: number) => {
  expect(point).not.toBeNull();
  expect(point!.x).toBeCloseTo(x, 4);
  expect(point!.y).toBeCloseTo(y, 4);
};

describe('a click on the monitor as a place in the file’s picture', () => {
  it('reads the canvas inside the black bars of the monitor', () => {
    // A phone canvas in an 800 by 600 monitor is 337.5 wide, with 231.25 of black on each side.
    const monitor = { left: 10, top: 20, width: 800, height: 600 };
    near(canvasPoint(monitor, PHONE, 10 + 400, 20 + 300), 540, 960);
    near(canvasPoint(monitor, PHONE, 10 + 231.25, 20), 0, 0);
  });

  it('finds a wide picture in a phone canvas, and nothing above it', () => {
    const picture = placed({}, PHONE);
    near(toPicture(picture, { x: 540, y: 960 }), 0.5, 0.5);
    // The picture is 607.5 high and starts at 656.25.
    near(toPicture(picture, { x: 270, y: 808.125 }), 0.25, 0.25);
    expect(toPicture(picture, { x: 540, y: 100 })).toBeNull();
  });

  it('follows a picture that is enlarged and moved to fill a phone canvas', () => {
    const picture = placed({ scale: 1920 / 607.5, x: 0.1 }, PHONE);
    near(toPicture(picture, { x: 648, y: 960 }), 0.5, 0.5);
    near(toPicture(picture, { x: 540, y: 1920 }), 0.5 - 108 / (1920 * (1920 / 1080)), 1);
  });

  it('counts from the whole picture’s edges when the clip is cropped', () => {
    // The right half, 960 by 1080, sits in the middle of the canvas.
    const picture = placed({ cropLeft: 0.5 });
    near(toPicture(picture, { x: 960, y: 540 }), 0.75, 0.5);
    near(toPicture(picture, { x: 480, y: 270 }), 0.5, 0.25);
    expect(toPicture(picture, { x: 400, y: 540 })).toBeNull();
  });

  it('turns back a clip that is turned clockwise', () => {
    // The top of the picture points right.
    near(toPicture(placed({ rotation: 90 }), { x: 1230, y: 540 }), 0.5, 0.25);
    near(toPicture(placed({ rotation: 180 }), { x: 480, y: 270 }), 0.75, 0.75);
  });

  it('mirrors back a flipped clip, also a cropped one', () => {
    near(toPicture(placed({ flipX: true }), { x: 480, y: 270 }), 0.75, 0.25);
    near(toPicture(placed({ flipX: true, cropLeft: 0.5 }), { x: 480, y: 540 }), 1, 0.5);
  });

  it('knows that a crop that moves cuts the picture where it lies', () => {
    const keyframes = [
      { time: 0, transform: { cropLeft: 0 }, ease: 'linear' },
      { time: 4, transform: { cropLeft: 0.5 }, ease: 'linear' },
    ] as MediaClip['keyframes'];
    const clip = media('a', 0, 0, 10, { keyframes });
    const at = placePicture(clip, 4, WIDE, WIDE);
    near(toPicture(at, { x: 1440, y: 540 }), 0.75, 0.5);
    expect(toPicture(at, { x: 480, y: 540 })).toBeNull();
    near(toPicture(placePicture(clip, 0, WIDE, WIDE), { x: 480, y: 540 }), 0.25, 0.5);
    // Flipped first and cut after: what goes is the left of what is seen, the file's right.
    const flipped = { ...clip, transform: { ...transformOf(clip), flipX: true } };
    const mirrored = placePicture(flipped, 4, WIDE, WIDE);
    near(toPicture(mirrored, { x: 1440, y: 540 }), 0.25, 0.5);
    expect(toPicture(mirrored, { x: 480, y: 540 })).toBeNull();
  });

  it('goes back to the same place on the canvas, everything at once', () => {
    const picture = placed(
      { rotation: 33, scale: 1.7, x: 0.08, y: -0.05, cropTop: 0.2, cropRight: 0.1, flipY: true },
      PHONE
    );
    const back = toCanvas(picture, toPicture(picture, { x: 500, y: 900 })!);
    near(back, 500, 900);
    const [a, b, c, d, e, f] = picture.matrix;
    near({ x: a * 0.3 + c * 0.6 + e, y: b * 0.3 + d * 0.6 + f }, ...values(picture, 0.3, 0.6));
  });
});

const values = (picture: ReturnType<typeof placed>, x: number, y: number): [number, number] => {
  const point = toCanvas(picture, { x, y });
  return [point.x, point.y];
};

describe('a box drawn on the monitor', () => {
  it('has its edges in order, whichever way it was drawn, and stops at the picture’s edge', () => {
    const picture = placed({}, PHONE);
    const box = toPictureBox(picture, { x: 540, y: 960 }, { x: 270, y: 100 });
    expect(box).toEqual({ x1: 0.25, y1: 0, x2: 0.5, y2: 0.5 });
  });

  it('is none when it holds no part of the picture', () => {
    expect(toPictureBox(placed({}, PHONE), { x: 10, y: 10 }, { x: 900, y: 300 })).toBeNull();
  });
});
