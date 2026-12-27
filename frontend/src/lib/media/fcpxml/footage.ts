// The stretches of footage a clip plays, as this editor's clips: at one speed, along a ramp, backward or held.
import { makeMediaClip, type MediaClip, type SpeedKeyframe } from '@scarlet/timeline';
import { onTimeline, pieceAt, valueAt, type Clock, type Piece, type Span } from './clock.js';

/** Drops what floating point leaves behind, far under a frame. */
const round = (n: number): number => Number(n.toFixed(9));

/** Slower than this is a held frame. */
const HELD = 0.01;
/** What a speed ramp's points may be. */
const RAMP_MIN = 0.1;
const RAMP_MAX = 32;

export interface Playing {
  mediaId: string;
  /** The footage's length, where it has one. */
  duration?: number;
  still: boolean;
  /** Where the footage's own clock starts, such as its timecode. */
  origin: number;
  /** The element's own clock, and what it plays of the footage. */
  own: Clock;
  pieces: Piece[];
  fps: number;
}

/** A part of a clip that plays one way: forward (1), backward (-1) or not at all (0). */
interface Stretch {
  way: number;
  start: number;
  end: number;
  speeds: SpeedKeyframe[];
}

const wholeFrame = (time: number, fps: number) => Math.round(time * fps) / fps;

/** The clip's time, cut where it turns round, stops or starts: one clip here can't do two of those. */
function stretches({ own, pieces, fps }: Playing, [start, end]: Span): Stretch[] {
  const edges = pieces
    .slice(1)
    .map((piece) => onTimeline(own, piece.time))
    .filter((edge) => edge > start && edge < end)
    .sort((a, b) => a - b);
  const out: Stretch[] = [];
  let from = start;
  for (const to of [...edges, end]) {
    const middle = ((from + to) / 2 - own.at) / own.rate;
    const speed = pieceAt(pieces, middle).speed / own.rate;
    const way = Math.abs(speed) < HELD ? 0 : Math.sign(speed);
    const last = out.at(-1);
    const point = { speed: Math.abs(speed), ease: 'hold' as const };
    if (last?.way === way) {
      last.speeds.push({ ...point, time: round(from - last.start) });
      last.end = to;
    } else {
      out.push({ way, start: from, end: to, speeds: [{ ...point, time: 0 }] });
    }
    from = to;
  }
  return out
    .map((s) => ({ ...s, start: wholeFrame(s.start, fps), end: wholeFrame(s.end, fps) }))
    .filter((s) => s.end - s.start > 0.5 / fps);
}

export interface Fitted {
  clips: MediaClip[];
  /** Part of what the file plays lies outside the footage, and was left out. */
  short: boolean;
}

/** The clips that play a stretch of the timeline from one piece of footage. */
export function footageClips(playing: Playing, span: Span): Fitted {
  const { mediaId, own, pieces, origin, still, fps } = playing;
  if (still) {
    const at = wholeFrame(span[0], fps);
    const length = wholeFrame(span[1], fps) - at;
    return { clips: length > 0 ? [makeMediaClip(mediaId, 0, length, at)] : [], short: false };
  }
  const total = playing.duration ?? Infinity;
  const read = (time: number) => valueAt(pieces, (time - own.at) / own.rate) - origin;
  let short = false;
  const clips = stretches(playing, span).flatMap(({ way, start, end, speeds }): MediaClip[] => {
    let length = end - start;
    if (way === 0) {
      const frame = Math.max(0, Math.min(read(start), total - 1 / fps));
      const extra = { freezeFrame: true };
      return [makeMediaClip(mediaId, round(frame), round(frame + length), start, extra)];
    }
    let used = Math.abs(read(end) - read(start));
    const speed = used / length;
    let sourceIn = Math.min(read(start), read(end));
    // Rounding to whole frames can put a clip a hair outside its footage: it plays that much sooner or later.
    const hair = (2 / fps) * speed + 1e-6;
    if (sourceIn < 0 && sourceIn > -hair) sourceIn = 0;
    const over = sourceIn + used - total;
    if (over > 0 && over <= hair) sourceIn = Math.max(0, sourceIn - over);
    const outside = sourceIn < 0 || over > hair;
    if (outside) {
      short = true;
      length = Math.floor(((total - sourceIn) / speed) * fps + 1e-6) / fps;
      if (sourceIn < 0 || way < 0 || !(length > 0)) return [];
      used = length * speed;
    }
    const ramp =
      !outside &&
      speeds.length > 1 &&
      speeds.every((point) => point.speed >= RAMP_MIN && point.speed <= RAMP_MAX);
    return [
      makeMediaClip(mediaId, round(sourceIn), round(sourceIn + used), start, {
        ...(way < 0 && { reverse: true }),
        ...(ramp ? { speedKeyframes: speeds } : { speed: round(speed) }),
      }),
    ];
  });
  return { clips, short };
}
