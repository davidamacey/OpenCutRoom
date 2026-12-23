// Calls to cutroom's generation, takes and job routes.
import { apiGet, apiPost } from '#lib/api/http.js';
import type { GenRequest, Job, ModelsResponse, Page, Take, TakeView } from './types.js';

/** "Use" reads the timeline and saves a change before it answers. */
const USE_TIMEOUT_MS = 120_000;

const project = (id: string) => `/projects/${encodeURIComponent(id)}`;
export const genModels = () => apiGet<ModelsResponse>('/gen/models');

export async function generate(projectId: string, request: GenRequest): Promise<Job> {
  const kind = request.video ? 'video' : 'image';
  const path = `${project(projectId)}/gen/${kind}`;
  return (await apiPost<{ job: Job }>(path, request.params)).job;
}

export const listJobs = (projectId: string) =>
  apiGet<Page<Job>>(`/jobs?project=${encodeURIComponent(projectId)}&limit=50`);

export const cancelJob = (jobId: string) =>
  apiPost<unknown>(`/jobs/${encodeURIComponent(jobId)}/cancel`);

export const listTakes = (projectId: string, clipId: string, cursor: string | null = null) => {
  const query = new URLSearchParams({ clip: clipId });
  if (cursor) query.set('cursor', cursor);
  return apiGet<Page<TakeView>>(`${project(projectId)}/takes?${query}`);
};

export const useTake = (projectId: string, takeId: string) =>
  apiPost<{ take: Take; change_id: string | null }>(
    `${project(projectId)}/takes/${encodeURIComponent(takeId)}/use`,
    undefined,
    { timeoutMs: USE_TIMEOUT_MS }
  );
