// The generation jobs of one project, and the requests behind them so a failed one can be sent again.
import type { GenRequest, Job } from './types.js';

const KEPT_REQUESTS = 50;

export const isActive = (job: Job) => job.state === 'queued' || job.state === 'running';

/** This project's generation jobs, newest first. */
export function generationJobs(jobs: Job[], projectId: string): Job[] {
  return jobs
    .filter((j) => j.kind.startsWith('gen_') && j.project === projectId)
    .sort((a, b) => b.created_at - a.created_at);
}

/** Jobs that were running in `before` and have succeeded in `after`. */
export function finished(before: Job[], after: Job[]): Job[] {
  const running = new Set(before.filter(isActive).map((j) => j.id));
  return after.filter((j) => j.state === 'succeeded' && running.has(j.id));
}

export type Requests = [jobId: string, request: GenRequest][];

export function remember(requests: Requests, jobId: string, request: GenRequest): Requests {
  return [...requests.filter(([id]) => id !== jobId), [jobId, request] as Requests[number]].slice(
    -KEPT_REQUESTS
  );
}

/** Saved requests, ignoring anything that is not what `remember` wrote. */
export function readRequests(text: string | null): Requests {
  try {
    const value: unknown = JSON.parse(text ?? '[]');
    if (!Array.isArray(value)) return [];
    return value.filter(
      (entry): entry is Requests[number] =>
        Array.isArray(entry) &&
        typeof entry[0] === 'string' &&
        typeof entry[1]?.params?.prompt === 'string'
    );
  } catch {
    return [];
  }
}
