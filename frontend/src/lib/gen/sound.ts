// The choices of the Sound tab: the models, the length and tempo of the cut, and the request made from them.
import { clipEnd, type MediaAsset, type MediaClip, type Timeline } from '@scarlet/timeline';
import type { MusicReading } from '@scarlet/shared';
import type { SoundKind, SoundLimits, SoundResult } from '#lib/api/generated/types.gen.js';
import type { GenModel, Job, SoundJobRequest } from './types.js';

export function soundModels(models: GenModel[], sound: SoundKind): GenModel[] {
  return models.filter((m) => m.kind === 'sound' && m.capabilities.includes(sound));
}

export interface Span {
  from: number;
  to: number;
  /** It is one chosen clip, not the whole cut. */
  clip: boolean;
}

/** The chosen clip's stretch of the timeline, else the whole cut; null for an empty timeline. */
export function cutSpan(timeline: Timeline | null, clipId: string | null): Span | null {
  const clips = timeline?.tracks.flatMap((t) => t.clips) ?? [];
  const chosen = clips.find((c) => c.id === clipId);
  if (chosen) return { from: chosen.timelineIn, to: clipEnd(chosen), clip: true };
  const end = clips.reduce((longest, c) => Math.max(longest, clipEnd(c)), 0);
  return end > 0 ? { from: 0, to: end, clip: false } : null;
}

export function fitSeconds(seconds: number, limits: SoundLimits): number {
  const rounded = Math.round(seconds * 10) / 10;
  return Math.min(Math.max(rounded, limits.min_seconds), limits.max_seconds);
}

/** The chosen sound clip, else the one of a sound file that plays longest inside the span. */
export function musicIn(
  timeline: Timeline | null,
  media: MediaAsset[],
  span: Span,
  clipId: string | null
): MediaClip | null {
  const sounds = new Set(media.filter((m) => m.kind === 'audio').map((m) => m.id));
  const clips = (timeline?.tracks ?? [])
    .filter((t) => t.kind === 'audio')
    .flatMap((t) => t.clips)
    .filter((c): c is MediaClip => c.kind === 'media' && c.enabled !== false)
    .filter((c) => sounds.has(c.mediaId));
  const shared = (c: MediaClip) =>
    Math.min(clipEnd(c), span.to) - Math.max(c.timelineIn, span.from);
  const playing = clips.filter((c) => shared(c) > 0).sort((a, b) => shared(b) - shared(a));
  return playing.find((c) => c.id === clipId) ?? playing[0] ?? null;
}

/** The tempo of a music clip as the cut plays it, or why there is none to ask for. */
export function cutTempo(
  clip: MediaClip,
  reading: MusicReading,
  range: SoundLimits['bpm']
): { bpm: number } | { why: string } {
  if ('unclear' in reading.tempo)
    return { why: `The tempo of the music is unclear: ${reading.tempo.unclear}` };
  const bpm = Math.round(reading.tempo.bpm * (clip.speed ?? 1));
  if (range && (bpm < range.min || bpm > range.max))
    return {
      why: `The music plays at ${bpm} BPM, and this model takes ${range.min} to ${range.max}.`,
    };
  return { bpm };
}

export interface SoundForm {
  sound: SoundKind;
  prompt: string;
  model: GenModel;
  seconds: number;
  bpm: number | null;
  count: number;
  branch?: string;
}

/** A request with only what the model takes. The sounds go to the media bin; they are placed after listening. */
export function buildSoundRequest(form: SoundForm): SoundJobRequest {
  const { sound, model } = form;
  const takesTempo = sound === 'music' && model.limits?.accepts.includes('bpm');
  return {
    params: {
      sound,
      prompt: form.prompt.trim(),
      model: model.id,
      seconds: form.seconds,
      ...(takesTempo && form.bpm !== null && { bpm: form.bpm }),
      count: Math.min(form.count, model.limits?.max_count ?? 1),
      branch: form.branch,
    },
  };
}

/** The result of a finished sound job, or null for any other job. */
export function soundResult(job: Job): SoundResult | null {
  if (job.kind !== 'gen_sound' || job.state !== 'succeeded') return null;
  const result = job.result as SoundResult | null;
  return Array.isArray(result?.items) ? result : null;
}
