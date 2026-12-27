// The angle viewer's pictures follow one clock, the player's playhead. Each is a muted media element of a camera's
// preview copy: it plays at the clock's speed and is moved back when it drifts, since elements keep their own time.

/** How many pictures play at once: each is a decoder at work. The rest are moved on once a second. */
export const MAX_PLAYING = 4;
/** A playing picture further than this from the clock is moved back to it. */
const DRIFT_S = 0.15;
/** A picture that does not play is moved on this often while the clock runs. */
const STEP_S = 1;
/** The playback rates every browser takes. */
const MIN_RATE = 0.0625;
const MAX_RATE = 16;

export interface Clock {
  playing: boolean;
  /** The player's shuttle speed, below zero in reverse. */
  rate: number;
}

export type Picture = Pick<
  HTMLMediaElement,
  'currentTime' | 'paused' | 'seeking' | 'playbackRate' | 'play' | 'pause'
>;

/** The cameras that play: the one on screen, then the first of the rest. */
export function playingCameras(cameras: readonly string[], onAir: string | null): Set<string> {
  const first = onAir && cameras.includes(onAir) ? [onAir] : [];
  return new Set([...first, ...cameras.filter((id) => id !== onAir)].slice(0, MAX_PLAYING));
}

/** Bring `picture` to where its camera is now: `shot`, or nowhere when the camera has no picture there. */
export function follow(
  picture: Picture,
  shot: { time: number; speed: number } | null,
  clock: Clock,
  live: boolean,
  fps: number
): void {
  const rate = shot ? clock.rate * shot.speed : 0;
  const run = live && clock.playing && rate >= MIN_RATE && rate <= MAX_RATE;
  if (!run && !picture.paused) picture.pause();
  if (!shot) return;
  if (run) {
    if (picture.playbackRate !== rate) picture.playbackRate = rate;
    // Refused when a newer load or pause overtakes it; the next tick asks again.
    if (picture.paused) void picture.play().catch(() => {});
  }
  const slack = run ? DRIFT_S : clock.playing && !live ? STEP_S : 0.5 / fps;
  if (!picture.seeking && Math.abs(picture.currentTime - shot.time) > slack) {
    picture.currentTime = shot.time;
  }
}
