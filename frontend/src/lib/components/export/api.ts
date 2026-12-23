// cutroom's export routes; each answers with a job (`#lib/api/jobs.js`). Every text in a job is shown as text.
import { startJob, type Job } from '#lib/api/jobs.js';

export type Quality = 'compressed' | 'high' | 'original';
export type { Job };

const exportsPath = (projectId: string) => `/projects/${encodeURIComponent(projectId)}/exports`;

export const startFilm = (
  projectId: string,
  body: { version: string; quality: Quality; ingest: boolean }
) => startJob(`${exportsPath(projectId)}/film`, body);

export const startHandoff = (
  projectId: string,
  body: { version: string; processed_audio: boolean }
) => startJob(`${exportsPath(projectId)}/handoff`, body);
