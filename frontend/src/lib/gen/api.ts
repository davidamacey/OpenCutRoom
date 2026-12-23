// Calls to cutroom's generation, takes and job routes.
import { ApiError, apiGet, sessionFetch } from '#lib/api/http.js';
import { API_BASE } from '#lib/api/transport.js';
import type { GenRequest, Job, ModelsResponse, Page, Take, TakeView } from './types.js';

const TIMEOUT_MS = 30_000;
/** "Use" reads the timeline and saves a change before it answers. */
const USE_TIMEOUT_MS = 120_000;

async function post<T>(path: string, body?: unknown, timeoutMs = TIMEOUT_MS): Promise<T> {
  const response = await sessionFetch(`${API_BASE}${path}`, {
    method: 'POST',
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(timeoutMs),
  });
  const data = (await response.json().catch(() => null)) as unknown;
  if (!response.ok) {
    const error = (data as { error?: { code?: string; message?: string } } | null)?.error;
    throw new ApiError(
      response.status,
      error?.code ?? 'request_failed',
      error?.message ?? `The server answered ${response.status}.`
    );
  }
  return data as T;
}

const project = (id: string) => `/projects/${encodeURIComponent(id)}`;
export const genModels = () => apiGet<ModelsResponse>('/gen/models');

export async function generate(projectId: string, request: GenRequest): Promise<Job> {
  const kind = request.video ? 'video' : 'image';
  const path = `${project(projectId)}/gen/${kind}`;
  return (await post<{ job: Job }>(path, request.params)).job;
}

export const listJobs = (projectId: string) =>
  apiGet<Page<Job>>(`/jobs?project=${encodeURIComponent(projectId)}&limit=50`);

export const cancelJob = (jobId: string) =>
  post<unknown>(`/jobs/${encodeURIComponent(jobId)}/cancel`);

export const listTakes = (projectId: string, clipId: string, cursor: string | null = null) => {
  const query = new URLSearchParams({ clip: clipId });
  if (cursor) query.set('cursor', cursor);
  return apiGet<Page<TakeView>>(`${project(projectId)}/takes?${query}`);
};

export const useTake = (projectId: string, takeId: string) =>
  post<{ take: Take; change_id: string | null }>(
    `${project(projectId)}/takes/${encodeURIComponent(takeId)}/use`,
    undefined,
    USE_TIMEOUT_MS
  );
