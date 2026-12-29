// A compound clip has no file of its own, so its waveform is put together from what is heard inside it, on the clock of
// the inside. The clip's own trim, speed and direction are then applied as to any recording.
import {
  clipEnd,
  compoundTimeline,
  flattened,
  isCompoundId,
  sourceAt,
  type MediaClip,
  type Timeline,
} from '@scarlet/timeline';
import type { WaveformLoader, WaveRequest } from './waveforms.js';

/** One clip heard inside a compound clip, with no more of it than places its sound. */
export interface InsideSound {
  clip: Pick<
    MediaClip,
    | 'kind'
    | 'mediaId'
    | 'audioTrack'
    | 'timelineIn'
    | 'sourceIn'
    | 'sourceOut'
    | 'speed'
    | 'speedKeyframes'
    | 'reverse'
  >;
  /** What is heard inside it, when it is a compound clip itself that could not be laid into this one. */
  inside?: InsideSound[];
}

/** Every clip heard inside the definition `id`, as the engine plays it. `hasSound` tells which recordings have any. */
export function soundInside(
  timeline: Timeline,
  id: string,
  hasSound: (mediaId: string) => boolean
): InsideSound[] {
  const definition = compoundTimeline(timeline, id);
  if (!definition) return [];
  return flattened(definition)
    .tracks.filter((track) => !track.muted && track.kind !== 'caption')
    .flatMap((track) => track.clips)
    .flatMap((c): InsideSound[] => {
      if (c.kind !== 'media' || c.enabled === false || c.volume <= 0 || c.freezeFrame) return [];
      const clip = {
        kind: c.kind,
        mediaId: c.mediaId,
        audioTrack: c.audioTrack,
        timelineIn: c.timelineIn,
        sourceIn: c.sourceIn,
        sourceOut: c.sourceOut,
        speed: c.speed,
        speedKeyframes: c.speedKeyframes,
        reverse: c.reverse,
      };
      if (isCompoundId(c.mediaId)) {
        return [{ clip, inside: soundInside(timeline, c.mediaId, hasSound) }];
      }
      return hasSound(c.mediaId) ? [{ clip }] : [];
    });
}

/** Peaks in each piece of a recording asked for, the same pieces the timeline's own tiles ask for. */
const PIECE = 256;

/** The loudest of the sounds in each of the `points` columns between the seconds `from` and `to` of the inside. */
async function mixedPeaks(
  loader: Pick<WaveformLoader, 'load'>,
  sounds: InsideSound[],
  { from, to, points }: WaveRequest
): Promise<number[]> {
  const step = (to - from) / points;
  const out = new Array<number>(points).fill(0);
  await Promise.all(
    sounds.map(async ({ clip, inside }) => {
      const media = clip as MediaClip;
      const end = clipEnd(media);
      const start = Math.max(from, media.timelineIn);
      const stop = Math.min(to, end);
      if (stop <= start) return;
      // The second of the recording heard at a second of the inside. It runs backwards in a reversed clip.
      const heard = (t: number) => sourceAt(media, Math.min(end, Math.max(media.timelineIn, t)));
      const rate = (clip.sourceOut - clip.sourceIn) / (end - media.timelineIn);
      // Pieces at least as fine as the columns, on a grid in the recording's time, so that trims ask for nothing new.
      const length = 2 ** Math.floor(Math.log2(PIECE * step * rate));
      const [a, b] = [heard(start), heard(stop)].sort((x, y) => x - y);
      const first = Math.floor(a / length);
      const pieces = await Promise.all(
        Array.from({ length: Math.ceil(b / length) - first }, (_, n) => {
          const request = {
            mediaId: clip.mediaId,
            from: (first + n) * length,
            to: (first + n + 1) * length,
            points: PIECE,
            audioTrack: clip.audioTrack,
          };
          return inside ? mixedPeaks(loader, inside, request) : loader.load(request);
        })
      );
      const bucket = length / PIECE;
      for (let i = Math.floor((start - from) / step); i < points && from + i * step < stop; i++) {
        const t = from + i * step;
        const [lo, hi] = [heard(t), heard(t + step)].sort((x, y) => x - y);
        const last = Math.ceil(hi / bucket);
        for (let n = Math.floor(lo / bucket); n < last; n++) {
          const peak = pieces[Math.floor(n / PIECE) - first]?.[n % PIECE] ?? 0;
          if (peak > out[i]) out[i] = peak;
        }
      }
    })
  );
  return out;
}

/** A loader for the waveform of a compound clip: its pieces are mixed from those `loader` reads of the recordings. */
export function compoundWaveforms(
  loader: Pick<WaveformLoader, 'load'>,
  sounds: InsideSound[]
): Pick<WaveformLoader, 'load'> {
  return { load: (request) => mixedPeaks(loader, sounds, request) };
}
