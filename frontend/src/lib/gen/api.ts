// Calls to cutroom's generation, takes and job routes. Same origin, so the session cookie travels by itself.
import { API_BASE } from '#lib/api/transport.js';
import type { GenRequest, Job, ModelsResponse, Page, Take, TakeView } from './types.js';

const TIMEOUT_MS = 30_000;
/** "Use" reads the timeline and saves a change before it answers. */
const USE_TIMEOUT_MS = 120_000;

async function call<T>(path: string, init: RequestInit = {}, timeoutMs = TIMEOUT_MS): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    ...init,
    signal: AbortSignal.timeout(timeoutMs),
  });
  const body = (await response.json().catch(() => null)) as unknown;
  if (!response.ok) {
    const error = (body as { error?: { message?: string } } | null)?.error;
    throw new Error(error?.message ?? `The server answered ${response.status}.`);
  }
  return body as T;
}

const project = (id: string) => `/projects/${encodeURIComponent(id)}`;
const json = (body: unknown): RequestInit => ({
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify(body),
});

export const genModels = () => call<ModelsResponse>('/gen/models');

export async function generate(projectId: string, request: GenRequest): Promise<Job> {
  const kind = request.video ? 'video' : 'image';
  const path = `${project(projectId)}/gen/${kind}`;
  return (await call<{ job: Job }>(path, json(request.params))).job;
}

export const listJobs = (projectId: string) =>
  call<Page<Job>>(`/jobs?project=${encodeURIComponent(projectId)}&limit=50`);

export const cancelJob = (jobId: string) =>
  call<unknown>(`/jobs/${encodeURIComponent(jobId)}/cancel`, { method: 'POST' });

export const listTakes = (projectId: string, clipId: string, cursor: string | null = null) => {
  const query = new URLSearchParams({ clip: clipId });
  if (cursor) query.set('cursor', cursor);
  return call<Page<TakeView>>(`${project(projectId)}/takes?${query}`);
};

export const useTake = (projectId: string, takeId: string) =>
  call<{ take: Take; change_id: string | null }>(
    `${project(projectId)}/takes/${encodeURIComponent(takeId)}/use`,
    { method: 'POST' },
    USE_TIMEOUT_MS
  );
