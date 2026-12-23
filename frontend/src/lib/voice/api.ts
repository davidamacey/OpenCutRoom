// cutroom's voice routes (crates/cutroom-suite/src/voice/routes.rs) and the job routes they answer with.
// Voice names and service messages are shown as text only.
import { API_BASE } from '#lib/api/transport.js';

const TIMEOUT_MS = 30_000;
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

export interface Job {
  id: string;
  state: 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled';
  /** 0 to 1. */
  progress: number;
  message: string | null;
  result: unknown;
  error: string | null;
}

export interface Words {
  model: string;
  voice: string;
  text: string;
  speed?: number;
}

async function call<T>(path: string, body?: object): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    ...(body && {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    }),
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  const answer = (await response.json().catch(() => null)) as {
    error?: { message?: string } | string | null;
  } | null;
  if (!response.ok || answer === null) {
    const error = answer?.error;
    const message = typeof error === 'object' ? error?.message : error;
    throw new Error(message ?? `The server answered ${response.status}.`);
  }
  return answer as T;
}

const project = (id: string) => `/projects/${encodeURIComponent(id)}/audio`;
const start = async (path: string, body: object) => (await call<{ job: Job }>(path, body)).job;

export const capabilities = () => call<Capabilities>('/voice/capabilities');

export async function listVoices(): Promise<Voice[]> {
  const voices: Voice[] = [];
  let cursor: string | null = null;
  for (let page = 0; page < MAX_PAGES; page += 1) {
    const query: string = cursor ? `&cursor=${encodeURIComponent(cursor)}` : '';
    const answer: { items: Voice[]; next_cursor: string | null } = await call(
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
export const startNarration = (projectId: string, words: Words, at: number) =>
  start(`${project(projectId)}/narrate`, { ...words, at });
export const startClean = (projectId: string, clipId: string) =>
  start(`${project(projectId)}/clean`, { clip_id: clipId });
export const startSeparate = (
  projectId: string,
  clipId: string,
  prompt: string,
  keep: 'sound' | 'rest'
) => start(`${project(projectId)}/separate`, { clip_id: clipId, prompt, keep });
export const getJob = (id: string) => call<Job>(`/jobs/${encodeURIComponent(id)}`);
export const cancelJob = (id: string) =>
  call<unknown>(`/jobs/${encodeURIComponent(id)}/cancel`, {});
