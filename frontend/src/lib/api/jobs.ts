// cutroom's job routes (`/api/jobs`), shared by every feature that starts long work.
import { apiGet, apiPost } from '#lib/api/http.js';
import type { Job as ApiJob, JobState } from '#lib/api/generated/types.gen.js';

export type { JobState };
/** A job as `GET /api/jobs/{id}` answers it; `progress` is 0 to 1, and every text in it is shown as text. */
export type Job = ApiJob;

export const isFinished = (job: Pick<Job, 'state'>) =>
  job.state === 'succeeded' || job.state === 'failed' || job.state === 'cancelled';

export const getJob = (id: string) => apiGet<Job>(`/jobs/${encodeURIComponent(id)}`);

export async function cancelJob(id: string): Promise<void> {
  await apiPost<unknown>(`/jobs/${encodeURIComponent(id)}/cancel`);
}

/** Starts a job at `path` (a `{"job": ...}` answer, 202). */
export async function startJob(path: string, body?: unknown): Promise<Job> {
  return (await apiPost<{ job: Job }>(path, body)).job;
}
