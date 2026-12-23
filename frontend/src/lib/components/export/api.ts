// cutroom's export routes and the job routes they answer with. Every text in a job is shown as text.
import { API_BASE } from '#lib/api/transport.js';

export type Quality = 'compressed' | 'high' | 'original';
export type JobState = 'queued' | 'running' | 'succeeded' | 'failed' | 'cancelled';

export interface Job {
  id: string;
  state: JobState;
  /** 0 to 1. */
  progress: number;
  message: string | null;
  result: unknown;
  error: string | null;
}

const TIMEOUT_MS = 30_000;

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
    error?: { message?: string };
  } | null;
  if (!response.ok || answer === null) {
    throw new Error(answer?.error?.message ?? `The server answered ${response.status}.`);
  }
  return answer as T;
}

const exportsPath = (projectId: string) => `/projects/${encodeURIComponent(projectId)}/exports`;

export async function startFilm(
  projectId: string,
  body: { version: string; quality: Quality; ingest: boolean }
): Promise<Job> {
  return (await call<{ job: Job }>(`${exportsPath(projectId)}/film`, body)).job;
}

export async function startHandoff(
  projectId: string,
  body: { version: string; processed_audio: boolean }
): Promise<Job> {
  return (await call<{ job: Job }>(`${exportsPath(projectId)}/handoff`, body)).job;
}

export function getJob(id: string): Promise<Job> {
  return call<Job>(`/jobs/${encodeURIComponent(id)}`);
}

export async function cancelJob(id: string): Promise<void> {
  await call(`/jobs/${encodeURIComponent(id)}/cancel`, {});
}
