/**
 * The cutroom routes the settings page calls. The shapes are written here until the server's `openapi.json` is
 * generated into the app's API types.
 */
import type { ServiceCheck, SuiteCheckRequest } from '#lib/api/generated/index.js';
import { API_BASE } from '#lib/api/transport.js';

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

export interface GenModel {
  id: string;
  name?: string;
  kind?: string;
  state?: string;
  available?: boolean;
  reason?: string | null;
}

const TIMEOUT_MS = 20_000;

/** One call to cutroom's `/api`: JSON in and out, a deadline, and the server's error message on failure. */
export async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    method,
    headers: body === undefined ? undefined : { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  const data: unknown = await response.json().catch(() => undefined);
  if (!response.ok) {
    const message = (data as { error?: { message?: string } } | undefined)?.error?.message;
    throw new Error(message ?? `The server answered ${response.status}.`);
  }
  return data as T;
}

export const settingsApi = {
  status: () => request<Status>('GET', '/status'),
  settings: () => request<Settings>('GET', '/settings'),
  saveSettings: (patch: SettingsPatch) => request<Settings>('PATCH', '/settings', patch),
  /** Test a suite connection with the typed values, else what is saved. */
  check: (body: SuiteCheckRequest) => request<ServiceCheck>('POST', '/settings/check', body),
  genModels: () => request<{ items: GenModel[] }>('GET', '/gen/models').then((r) => r.items),
};

export const errorText = (err: unknown) => (err instanceof Error ? err.message : String(err));
