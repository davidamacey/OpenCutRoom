/** The cutroom routes the settings page calls. */
import type { ServiceCheck, SuiteCheckRequest } from '#lib/api/generated/index.js';
import { apiRequest } from '#lib/api/http.js';

export type SuiteId = 'openprocessor' | 'hearth' | 'transcribe';

export type Settings = {
  [K in SuiteId as `${K}_url`]: string | null;
} & {
  [K in SuiteId as `${K}_key_set`]: boolean;
} & {
  fcp_path_from: string | null;
  fcp_path_to: string | null;
  films_dir: string | null;
  transcribe_backend_url: string | null;
  transcribe_backend_token_set: boolean;
  cues_enabled: boolean;
  cues_emotion: boolean;
};

/** Keys are write-only: a key is sent to set it, `""` to remove it, and is never returned. */
export type SettingsPatch = Partial<
  Record<`${SuiteId}_url` | `${SuiteId}_key`, string> &
    Record<'fcp_path_from' | 'fcp_path_to' | 'films_dir', string> &
    Record<'transcribe_backend_url' | 'transcribe_backend_token', string> &
    Record<'cues_enabled' | 'cues_emotion', boolean>
>;

export interface ServiceStatus {
  configured: boolean;
  reachable: boolean;
  reason?: string | null;
}

export interface Status {
  /** cutroom's version. */
  version?: string;
  suite?: Partial<Record<SuiteId, ServiceStatus>>;
}

export const settingsApi = {
  status: () => apiRequest<Status>('GET', '/status'),
  settings: () => apiRequest<Settings>('GET', '/settings'),
  saveSettings: (patch: SettingsPatch) => apiRequest<Settings>('PATCH', '/settings', patch),
  /** Test a suite connection with the typed values, else what is saved. */
  check: (body: SuiteCheckRequest) => apiRequest<ServiceCheck>('POST', '/settings/check', body),
};
