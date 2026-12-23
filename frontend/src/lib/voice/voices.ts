// Pure helpers of the narration dialog and the sound actions.
import type { Timeline } from '@scarlet/timeline';
import type { Voice } from '#lib/api/voice.js';

/** The server speaks at most this much in a preview. */
export const PREVIEW_CHARS = 200;

export const voiceKey = (voice: Voice) => `${voice.model}|${voice.id}`;

/** Voices by model, in the order the server gave them. */
export function byModel(voices: Voice[]): { model: string; name: string; voices: Voice[] }[] {
  const groups = new Map<string, { model: string; name: string; voices: Voice[] }>();
  for (const voice of voices) {
    const group = groups.get(voice.model) ?? {
      model: voice.model,
      name: voice.model_name,
      voices: [],
    };
    group.voices.push(voice);
    groups.set(voice.model, group);
  }
  return [...groups.values()];
}

export function voiceLabel(voice: Voice): string {
  const notes = [voice.saved ? 'saved' : null, voice.language].filter(Boolean);
  return notes.length ? `${voice.name} (${notes.join(', ')})` : voice.name;
}

/** The start of `text` for a preview, cut by characters as the server counts them. */
export function previewText(text: string): string {
  return Array.from(text.trim()).slice(0, PREVIEW_CHARS).join('');
}

/** The one selected clip that plays a media file, if exactly one is selected. */
export function selectedMediaClip(timeline: Timeline | null, ids: string[]): string | null {
  if (!timeline || ids.length !== 1) return null;
  for (const track of timeline.tracks) {
    const clip = track.clips.find((c) => c.id === ids[0]);
    if (clip) return clip.kind === 'media' ? clip.id : null;
  }
  return null;
}

/** Seconds as m:ss.s. */
export function clock(seconds: number): string {
  const tenths = Math.round(Math.max(0, seconds) * 10);
  const minutes = Math.floor(tenths / 600);
  return `${minutes}:${((tenths - minutes * 600) / 10).toFixed(1).padStart(4, '0')}`;
}
