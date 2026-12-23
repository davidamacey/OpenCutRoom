// cutroom's cue routes (crates/cutroom-suite/src/cues/routes.rs).
import type { CueLink, CueList } from '#lib/api/generated/index.js';
import { apiGet, apiRequest } from '#lib/api/http.js';

export type { CueList };

const at = (project: string, media: string) =>
  `/projects/${encodeURIComponent(project)}/media/${encodeURIComponent(media)}/cues`;

/** Reading a long file's cues pages through OpenTranscribe, so it may take longer than an ordinary call. */
const READ_TIMEOUT_MS = 120_000;

export const cuesApi = {
  list: (project: string, media: string) =>
    apiGet<CueList>(at(project, media), { timeoutMs: READ_TIMEOUT_MS }),
  link: (project: string, media: string, fileUuid: string) =>
    apiRequest<CueLink>('PUT', `${at(project, media)}/link`, { file_uuid: fileUuid }),
  unlink: (project: string, media: string) =>
    apiRequest<void>('DELETE', `${at(project, media)}/link`),
};
