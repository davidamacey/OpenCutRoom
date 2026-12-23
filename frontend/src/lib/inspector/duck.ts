// Dip a clip, such as music, under speech. The engine's change route takes no `duckUnderSpeech` step (only its MCP
// server expands one), so the level keys are made here with the same Scarlet function and the same defaults
// (packages/mcp/src/music-dips.ts at v0.1.1538).
import {
  dipKeyframes,
  mergeRanges,
  type TimeRange,
  type Timeline,
  type TimelineOp,
  type Transcript,
} from '@scarlet/timeline';
import { updateOps } from '#lib/timeline/patch.js';
import { cutWords } from '#lib/transcript/transcriptMap.js';
import { clamp, RANGES } from './numbers';
import { mediaClip } from './targets';

const FADE_DOWN = 0.3;
const FADE_UP = 0.8;
/** Speech closer than this shares one dip. */
const MIN_GAP = 2;

/** Where someone speaks in the cut, on any recording but `except` (a song's own words are not speech to dip under). */
export function speechRanges(
  timeline: Timeline,
  transcripts: readonly Transcript[],
  except: string
): TimeRange[] {
  const words = cutWords(
    timeline,
    transcripts.filter((t) => t.mediaId !== except)
  );
  return mergeRanges(
    words.flatMap((w) => w.placements.map(({ start, end }) => ({ start, end }))),
    MIN_GAP
  );
}

/**
 * Null when no speech plays over the clip, which leaves its level keys as they are; empty when it is already ducked
 * this way.
 */
export function duckOps(
  timeline: Timeline,
  clipId: string,
  speech: readonly TimeRange[],
  depthDb: number
): TimelineOp[] | null {
  const found = mediaClip(timeline, clipId);
  if (!found) return null;
  const { keys, dips } = dipKeyframes(found.clip, speech, {
    depth: clamp(depthDb, RANGES.duckDb),
    down: FADE_DOWN,
    up: FADE_UP,
  });
  return dips.length ? updateOps(found.clip, { ...found.clip, volumeKeyframes: keys }) : null;
}
