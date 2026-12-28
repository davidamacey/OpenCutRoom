// cutroom's voice routes (crates/cutroom-suite/src/voice/routes.rs); each start answers with a job.
// Voice names and service messages are shown as text only.
import { apiGet } from '#lib/api/http.js';
import type { Keep, SeparatePreset, VoiceLicence } from '#lib/api/generated/types.gen.js';
import { startJob } from '#lib/api/jobs.js';
import { API_BASE } from '#lib/api/transport.js';

/** Pages of 200 voices read at most. */
const MAX_PAGES = 10;

export interface Voice {
  model: string;
  model_name: string;
  id: string;
  name: string;
  language: string | null;
  saved: boolean;
  /** Longest text the model speaks in one request. */
  max_chars: number;
  /** The terms of its model, when OpenSpeakers says. */
  licence?: VoiceLicence | null;
}

export interface Capability {
  ready: boolean;
  reason: string | null;
}

export interface Capabilities {
  clean: Capability;
  separate: Capability;
  narrate: Capability;
}

export interface Words {
  model: string;
  voice: string;
  text: string;
  speed?: number;
}

const project = (id: string) => `/projects/${encodeURIComponent(id)}/audio`;
const start = startJob;

export const capabilities = () => apiGet<Capabilities>('/voice/capabilities');

export async function listVoices(): Promise<Voice[]> {
  const voices: Voice[] = [];
  let cursor: string | null = null;
  for (let page = 0; page < MAX_PAGES; page += 1) {
    const query: string = cursor ? `&cursor=${encodeURIComponent(cursor)}` : '';
    const answer = await apiGet<{ items: Voice[]; next_cursor: string | null }>(
      `/voice/voices?limit=200${query}`
    );
    voices.push(...answer.items);
    cursor = answer.next_cursor;
    if (!cursor) break;
  }
  return voices;
}

export const startPreview = (words: Words) => start('/voice/previews', words);
export const previewUrl = (id: string) => `${API_BASE}/voice/previews/${encodeURIComponent(id)}`;

// `branch` is the mix on screen. The job outlives it: another mix can be open when the sound is ready.
export const startNarration = (projectId: string, words: Words, at: number, branch?: string) =>
  start(`${project(projectId)}/narrate`, { ...words, at, branch });
export const startClean = (projectId: string, clipId: string, branch?: string) =>
  start(`${project(projectId)}/clean`, { clip_id: clipId, branch });
/** Cuts bars out of a song so that it plays `seconds`, or to the end of the picture. */
export const startFit = (projectId: string, clipId: string, seconds?: number, branch?: string) =>
  start(`${project(projectId)}/fit`, { clip_id: clipId, target_s: seconds, branch });
export const startSeparate = (
  projectId: string,
  clipId: string,
  prompt: string,
  keep: Keep,
  preset: SeparatePreset,
  branch?: string
) => start(`${project(projectId)}/separate`, { clip_id: clipId, prompt, keep, preset, branch });
