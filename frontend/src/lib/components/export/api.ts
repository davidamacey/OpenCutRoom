// cutroom's export routes, each answering with jobs (`#lib/api/jobs.js`; every text in one is shown as text), and
// the engine's file addresses its client has no method for.
import type { FilmBody } from '#lib/api/generated/types.gen.js';
import { apiPost } from '#lib/api/http.js';
import { startJob, type Job } from '#lib/api/jobs.js';
import { engine } from '#lib/engine/client.js';

export type Quality = 'compressed' | 'high' | 'original';
export type { Job };

const exportsPath = (projectId: string) => `/projects/${encodeURIComponent(projectId)}/exports`;

/** A job for each mix asked for, in order; `not_queued` names those a full queue did not take. */
export interface FilmsStarted {
  jobs: Job[];
  not_queued: string[];
}

export const startFilms = (projectId: string, body: FilmBody) =>
  apiPost<FilmsStarted>(`${exportsPath(projectId)}/film`, body);

export const startHandoff = (
  projectId: string,
  body: { version: string; branch?: string; processed_audio: boolean }
) => startJob(`${exportsPath(projectId)}/handoff`, body);

const versionFile = (projectId: string, version: string, file: string) =>
  `/projects/${encodeURIComponent(projectId)}/versions/${encodeURIComponent(version)}/${file}`;

/** One frame as a PNG at the video's own size (`w=full`, engine patches). */
export const stillUrl = (projectId: string, version: string, frame: number) =>
  engine.fileUrl(versionFile(projectId, version, 'frame'), { frame, w: 'full' });

/** The cut as an edit decision list, titled and named after `mix`: mixes can share a version. */
export const edlUrl = (projectId: string, version: string, mix: string) =>
  engine.fileUrl(versionFile(projectId, version, 'export.edl'), { branch: mix });
