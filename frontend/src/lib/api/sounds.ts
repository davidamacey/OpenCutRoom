// cutroom's routes for free sounds and music (crates/cutroom-gen/src/library/routes.rs). A search sends its words to
// the library named; nothing else here does. Titles, names and credit lines are shown as text only.
import { apiGet } from '#lib/api/http.js';
import { startJob } from '#lib/api/jobs.js';
import { API_BASE } from '#lib/api/transport.js';
import type {
  AddSound,
  AddedSound,
  LibrarySound,
  LibrarySounds,
  SoundKind,
  SoundLibrary,
  SoundSource,
} from '#lib/api/generated/types.gen.js';

export type { AddedSound, LibrarySound, SoundKind, SoundLibrary, SoundSource };

/** The service waits up to 25 seconds for a slow library. */
const SEARCH_TIMEOUT_MS = 35_000;

export interface SoundQuery {
  q: string;
  sound: SoundKind;
  source: SoundSource;
}

/** Whether free sounds can be searched for; sends nothing to a library. */
export const soundLibrary = () => apiGet<SoundLibrary>('/sounds');

export const searchSounds = (query: SoundQuery, cursor: string | null, signal?: AbortSignal) =>
  apiGet<LibrarySounds>(
    `/sounds/search?${new URLSearchParams({ ...query, ...(cursor && { cursor }) })}`,
    { signal, timeoutMs: SEARCH_TIMEOUT_MS }
  );

/** The address that plays a result, through this server. */
export const previewUrl = (address: string) =>
  `${API_BASE}/sounds/preview?url=${encodeURIComponent(address)}`;

export const startAddSound = (projectId: string, sound: AddSound) =>
  startJob(`/projects/${encodeURIComponent(projectId)}/sounds`, sound);
