// The editor's view of cutroom's editing cues (crates/cutroom-suite/src/cues): filtering and placing them on the
// timeline. Codes are untrusted model output: they are shown as text only.
import { sourceToTimeline, type Timeline } from '@scarlet/timeline';
import type { Cue, CueKind, CueSlot } from '#lib/api/generated/index.js';
import { mediaClipsFor } from '#lib/transcript/transcriptMap.js';

export type { Cue, CueKind, CueSlot };

export const CUE_KINDS: { id: CueKind; label: string }[] = [
  { id: 'event', label: 'Sounds' },
  { id: 'delivery', label: 'Delivery' },
  { id: 'emotion', label: 'Emotion' },
  { id: 'language', label: 'Language' },
];

export interface CueFilter {
  kinds: CueKind[];
  /** Cues a model scored below this are hidden; a cue without a score, or a person's, always shows. */
  minScore: number;
}

export const defaultFilter = (): CueFilter => ({ kinds: CUE_KINDS.map((k) => k.id), minScore: 0 });

export function filterCues(cues: Cue[], filter: CueFilter): Cue[] {
  return cues.filter(
    (cue) =>
      filter.kinds.includes(cue.kind) &&
      (cue.origin === 'person' || cue.score == null || cue.score >= filter.minScore)
  );
}

export interface PlacedCue {
  cue: Cue;
  clipId: string;
  trackId: string;
  /** Timeline seconds. */
  start: number;
  end: number;
}

/** Each cue where the clips of `mediaId` play it, cut to the part each clip keeps; a cue no clip keeps is left out. */
export function placeCues(cues: Cue[], timeline: Timeline, mediaId: string): PlacedCue[] {
  const placed: PlacedCue[] = [];
  for (const { trackId, clip } of mediaClipsFor(timeline, mediaId)) {
    for (const cue of cues) {
      const from = Math.max(cue.start, clip.sourceIn);
      const to = Math.min(cue.end, clip.sourceOut);
      if (from > to || (from === to && cue.start !== cue.end)) continue;
      const a = sourceToTimeline(clip, from);
      const b = sourceToTimeline(clip, to);
      placed.push({ cue, clipId: clip.id, trackId, start: Math.min(a, b), end: Math.max(a, b) });
    }
  }
  return placed.sort((x, y) => x.start - y.start);
}

/** The parts of voice context that have nothing, and why, as one line. */
export function slotNote(slots: CueSlot[]): string {
  return slots
    .filter((slot) => slot.state !== 'done')
    .map(
      (slot) =>
        `${slot.slot}: ${slot.state}${slot.reason ? ` (${slot.reason.replaceAll('_', ' ')})` : ''}`
    )
    .join('; ');
}
