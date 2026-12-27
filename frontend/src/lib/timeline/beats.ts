// The beat grid of a music file: read from the engine once, shown where the clips of that file play it.
import type { MusicReading, ScarletClient } from '@scarlet/shared';
import { clipEnd, sourceToTimeline, type Timeline } from '@scarlet/timeline';
import type { TimelineController } from './controller.svelte';
import { EPSILON } from './overlap';
import { engineError } from '#lib/engine/errors.js';
import { toast } from '#lib/stores/toast.svelte.js';

/** The engine reads at most this much of a file at once (Scarlet musicBeats.ts, MAX_MUSIC_SECONDS). */
const MOST_SECONDS = 20 * 60;

export type BeatReading = MusicReading & { mediaId: string };

/** A beat on the timeline. */
export interface Beat {
  time: number;
  /** 1 for the first beat of a bar; null before the first bar that was found. */
  bar_position: number | null;
  source: 'music-beats' | 'openprocessor';
  /** How sure the reading is of its tempo, 0 to 1. */
  confidence: number;
}

/**
 * The beats of `reading` on the timeline: for every clip on a sound track that plays that file, those inside its trim,
 * moved through its speed. `exclude` leaves out clips being dragged, whose beats move with them. An unclear tempo
 * gives no beats.
 */
export function beatsOn(
  timeline: Timeline | null,
  reading: BeatReading | null,
  exclude: readonly string[] = []
): Beat[] {
  if (!timeline || !reading || 'unclear' in reading.tempo) return [];
  const { confidence } = reading.tempo;
  const downbeats = new Set(reading.downbeats);
  let inBar: number | null = null;
  const positions = reading.beats.map((beat) => {
    inBar = downbeats.has(beat) ? 1 : inBar === null ? null : inBar + 1;
    return inBar;
  });
  const marks: Beat[] = [];
  for (const track of timeline.tracks) {
    if (track.kind !== 'audio') continue;
    for (const clip of track.clips) {
      if (clip.kind !== 'media' || clip.mediaId !== reading.mediaId) continue;
      if (clip.freezeFrame || clip.enabled === false || exclude.includes(clip.id)) continue;
      for (const [i, beat] of reading.beats.entries()) {
        if (beat < clip.sourceIn - EPSILON || beat > clip.sourceOut + EPSILON) continue;
        const time = sourceToTimeline(clip, beat);
        if (time < clip.timelineIn - EPSILON || time > clipEnd(clip) + EPSILON) continue;
        marks.push({ time, bar_position: positions[i], source: 'music-beats', confidence });
      }
    }
  }
  return marks.sort((a, b) => a.time - b.time);
}

/** Show the beats of a file, or hide them when they are shown already. */
export async function toggleBeats(
  controller: TimelineController,
  engine: Pick<ScarletClient, 'musicBeats'>,
  mediaId: string,
  /** The stretch a clip plays, read instead of the whole of a very long file. */
  stretch?: { from: number; to: number }
): Promise<void> {
  if (controller.beatReading?.mediaId === mediaId) {
    controller.beatReading = null;
    return;
  }
  if (controller.beatsLoading) return;
  controller.beatsLoading = true;
  const { session } = controller;
  const duration = session.project?.media.find((m) => m.id === mediaId)?.duration;
  try {
    const range = duration && duration > MOST_SECONDS ? (stretch ?? {}) : {};
    const reading = await engine.musicBeats(session.projectId, mediaId, range);
    controller.beatReading = { ...reading, mediaId };
    if ('unclear' in reading.tempo) toast.info(`No beat grid: ${reading.tempo.unclear}`);
    else if (!reading.beats.length) toast.info('No beat was found in this file.');
  } catch (e) {
    toast.error(`Could not read the beats: ${engineError(e)}`);
  } finally {
    controller.beatsLoading = false;
  }
}
