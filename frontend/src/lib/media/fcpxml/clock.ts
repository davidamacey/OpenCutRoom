// Final Cut's nested clocks. Every element has a clock of its own that its contents and its connected clips are placed
// on, and a time map can turn that clock into the footage's.
// Apple's pages: Timing Attributes, timeMap, conform-rate.
import { child, children, timeOf } from './xml.js';

/** A clock as the timeline sees it: its zero falls `at` seconds in, and one of its seconds takes `rate`. */
export interface Clock {
  at: number;
  rate: number;
}

export const onTimeline = (clock: Clock, time: number): number => clock.at + time * clock.rate;

/** A stretch of the timeline, in seconds. */
export type Span = readonly [start: number, end: number];

export const overlap = (a: Span, b: Span): Span => [Math.max(a[0], b[0]), Math.min(a[1], b[1])];

/** A straight stretch of a time map: from `time` on, the content is at `value` and runs at `speed`. */
export interface Piece {
  time: number;
  value: number;
  speed: number;
}

/**
 * How much faster footage of another rate plays: Final Cut plays 25 fps frame for frame in a 23.98 timeline, for
 * example, but leaves 30 fps in 24 alone (page: conform-rate, its chart).
 */
function conformSpeed(el: Element, sequenceRate: number): number {
  const conform = child(el, 'conform-rate');
  const source = Number(conform?.getAttribute('srcFrameRate'));
  if (!conform || conform.getAttribute('scaleEnabled') === '0' || !(source > 0)) return 1;
  const exact = [24, 30, 60].find((r) => Math.abs(source - (r * 1000) / 1001) < 0.01);
  const rate = exact ? (exact * 1000) / 1001 : source;
  const speed = (sequenceRate * Math.max(1, Math.round(rate / sequenceRate))) / rate;
  return Math.abs(speed - 1) < 0.05 ? speed : 1;
}

/** What an element's own clock plays of its content, as straight stretches in time order. The first reaches back. */
export function contentPieces(el: Element, sequenceRate: number): Piece[] {
  const conform = conformSpeed(el, sequenceRate);
  const map = child(el, 'timeMap');
  const points = (map ? children(map, 'timept') : [])
    .flatMap((point) => {
      const time = timeOf(point, 'time');
      const value = timeOf(point, 'value');
      return time === undefined || value === undefined ? [] : [{ time, value: value * conform }];
    })
    .sort((a, b) => a.time - b.time);
  const pieces: Piece[] = [];
  for (const [i, point] of points.slice(0, -1).entries()) {
    const next = points[i + 1]!;
    if (next.time - point.time < 1e-9) continue;
    const speed = (next.value - point.value) / (next.time - point.time);
    const last = pieces.at(-1);
    // Points on one line are one speed, however many the file writes.
    if (last && Math.abs(last.speed - speed) < 1e-6) continue;
    pieces.push({ ...point, speed });
  }
  return pieces.length ? pieces : [{ time: 0, value: 0, speed: conform }];
}

/** The content's own clock, for an element that holds other elements: at one speed, the average where it varies. */
export function contentClock(own: Clock, pieces: Piece[], start: number, duration: number): Clock {
  const from = valueAt(pieces, start);
  const speed =
    pieces.length > 1 && duration > 0
      ? (valueAt(pieces, start + duration) - from) / duration
      : pieces[0]!.speed;
  const rate = own.rate / (Math.abs(speed) < 1e-3 ? 1 : speed);
  return { at: onTimeline(own, start) - from * rate, rate };
}

/** The stretch of the map a time falls in. */
export const pieceAt = (pieces: Piece[], time: number): Piece =>
  pieces.findLast((p) => p.time <= time) ?? pieces[0]!;

/** The content's time at a time on the element's own clock. */
export function valueAt(pieces: Piece[], time: number): number {
  const piece = pieceAt(pieces, time);
  return piece.value + (time - piece.time) * piece.speed;
}
