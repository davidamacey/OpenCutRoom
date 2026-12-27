import type { ServiceStatus, Settings, SettingsPatch, SuiteId } from './api.js';

/** One entry per service the server can test: a service without a card does not compile. */
const SERVICES: Record<SuiteId, { name: string; unlocks: string }> = {
  openprocessor: {
    name: 'OpenProcessor',
    unlocks: 'Albums, moment search and people; finished films into the library.',
  },
  hearth: { name: 'Hearth', unlocks: 'Image and video generation.' },
  transcribe: { name: 'OpenTranscribe', unlocks: 'Transcripts with word times.' },
  openspeakers: { name: 'OpenSpeakers', unlocks: 'Voices and narration.' },
};

export const SUITE_SERVICES = (Object.keys(SERVICES) as SuiteId[]).map((id) => ({
  id,
  ...SERVICES[id],
}));

export interface SuiteDraft {
  url: string;
  /** A new key; empty leaves the saved one. */
  key: string;
  removeKey: boolean;
  /** `OpenProcessor` only: a new key for writing to the library. */
  writeKey: string;
  removeWriteKey: boolean;
}

export const suiteDraft = (settings: Settings, id: SuiteId): SuiteDraft => ({
  url: settings[`${id}_url`] ?? '',
  key: '',
  removeKey: false,
  writeKey: '',
  removeWriteKey: false,
});

/** Only what changed, so saving one field never rewrites another or a key. */
export function suitePatch(settings: Settings, id: SuiteId, draft: SuiteDraft): SettingsPatch {
  const patch: SettingsPatch = {};
  const url = draft.url.trim();
  if (url !== (settings[`${id}_url`] ?? '')) patch[`${id}_url`] = url;
  const key = draft.key.trim();
  if (draft.removeKey) patch[`${id}_key`] = '';
  else if (key) patch[`${id}_key`] = key;
  const writeKey = draft.writeKey.trim();
  if (draft.removeWriteKey) patch.openprocessor_write_key = '';
  else if (writeKey) patch.openprocessor_write_key = writeKey;
  return patch;
}

/** The typed values a test should use in place of the saved ones: what a save would change. */
export function typedSuiteValues(
  settings: Settings,
  id: SuiteId,
  draft: SuiteDraft
): { url?: string; key?: string } {
  const patch = suitePatch(settings, id, draft);
  const url = patch[`${id}_url`];
  const key = patch[`${id}_key`];
  return { ...(url != null && { url }), ...(key != null && { key }) };
}

const bare = (address: string) => address.trim().replace(/\/+$/, '');

/**
 * Whether saving would remove the saved key: the server does not let a key follow a changed address, so the key has
 * to be typed again with it.
 */
export function losesKey(
  keySet: boolean,
  savedUrl: string,
  draft: { url: string; key: string; removeKey: boolean }
): boolean {
  return keySet && !draft.removeKey && !draft.key.trim() && bare(draft.url) !== bare(savedUrl);
}

export interface CuesDraft {
  enabled: boolean;
  emotion: boolean;
  url: string;
  /** A new token; empty leaves the saved one. */
  token: string;
  removeToken: boolean;
}

export const cuesDraft = (settings: Settings): CuesDraft => ({
  enabled: settings.cues_enabled,
  emotion: settings.cues_emotion,
  url: settings.transcribe_backend_url ?? '',
  token: '',
  removeToken: false,
});

/** Only what changed, so the saved token is never overwritten by an empty field. */
export function cuesPatch(settings: Settings, draft: CuesDraft): SettingsPatch {
  const patch: SettingsPatch = {};
  if (draft.enabled !== settings.cues_enabled) patch.cues_enabled = draft.enabled;
  if (draft.emotion !== settings.cues_emotion) patch.cues_emotion = draft.emotion;
  const url = draft.url.trim();
  if (url !== (settings.transcribe_backend_url ?? '')) patch.transcribe_backend_url = url;
  const token = draft.token.trim();
  if (draft.removeToken) patch.transcribe_backend_token = '';
  else if (token) patch.transcribe_backend_token = token;
  return patch;
}

export interface FolderDraft {
  films_dir: string;
  fcp_path_from: string;
  fcp_path_to: string;
}

export const folderDraft = (settings: Settings): FolderDraft => ({
  films_dir: settings.films_dir ?? '',
  fcp_path_from: settings.fcp_path_from ?? '',
  fcp_path_to: settings.fcp_path_to ?? '',
});

export function folderPatch(settings: Settings, draft: FolderDraft): SettingsPatch {
  const patch: SettingsPatch = {};
  for (const field of ['films_dir', 'fcp_path_from', 'fcp_path_to'] as const) {
    const value = draft[field].trim();
    if (value !== (settings[field] ?? '')) patch[field] = value;
  }
  return patch;
}

/** The server's rule for a folder: a full path (`/...` or `C:\...`) with no `..` in it. */
const fullPath = (value: string) =>
  (value.startsWith('/') || /^[A-Za-z]:[\\/]/.test(value)) && !value.split(/[\\/]/).includes('..');

/** What is wrong with the films folder, or an empty string. */
export function filmsError(value: string): string {
  const films = value.trim();
  if (!films || fullPath(films)) return '';
  return 'The films folder must be a full path without “..”, for example /data/films.';
}

/** An empty string when the folders can be saved, otherwise what is wrong. */
export function folderError(draft: FolderDraft): string {
  const [from, to] = [draft.fcp_path_from, draft.fcp_path_to].map((v) => v.trim());
  const films = filmsError(draft.films_dir);
  if (films) return films;
  if (!from !== !to) return 'Give both Final Cut paths, or neither.';
  if (from && (!fullPath(from) || !fullPath(to))) return 'Both Final Cut paths must be full paths.';
  return '';
}

/** Empty (not set) or an http(s) address without a user or password in it. */
export function urlError(value: string): string {
  const text = value.trim();
  if (!text) return '';
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return 'This is not a web address.';
  }
  if (url.protocol !== 'http:' && url.protocol !== 'https:') {
    return 'The address must start with http or https.';
  }
  if (url.username || url.password) return 'Put the key in its own field, not in the address.';
  return '';
}

export interface Reach {
  state: 'ready' | 'partly' | 'off' | 'unknown';
  label: string;
}

/** A check's state in the server's words; its sentence is shown beside it. */
export function reach(status: ServiceStatus | undefined): Reach {
  if (!status) return { state: 'unknown', label: 'Not checked' };
  return { state: status.state, label: status.state_label };
}
