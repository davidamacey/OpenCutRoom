/**
 * The cutroom routes the settings page calls. The shapes are written here until the server's `openapi.json` is
 * generated into the app's API types.
 */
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
};

/** Keys are write-only: a key is sent to set it, `""` to remove it, and is never returned. */
export type SettingsPatch = Partial<
  Record<`${SuiteId}_url` | `${SuiteId}_key`, string> &
    Record<'fcp_path_from' | 'fcp_path_to' | 'films_dir', string>
>;

export type ModelInput = 'text' | 'image';

export interface ClaudeLogin {
  state: 'waiting' | 'done' | 'failed' | 'cancelled';
  url?: string;
  message?: string;
}

export interface Assistant {
  claude: { signed_in: boolean; login?: ClaudeLogin | null };
  local: { url: string | null; inputs: ModelInput[] };
}

export interface ServiceStatus {
  configured: boolean;
  reachable: boolean;
  reason?: string | null;
}

export interface Status {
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

export type LoginRequest = { action: 'start' | 'cancel' } | { action: 'code'; code: string };

const TIMEOUT_MS = 20_000;

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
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
  assistant: () => request<Assistant>('GET', '/assistant'),
  saveLocalModel: (local: { url: string; inputs: ModelInput[] }) =>
    request<Assistant>('PATCH', '/assistant', { local }),
  claudeLogin: (body: LoginRequest) =>
    request<ClaudeLogin | null>('POST', '/assistant/claude-login', body),
  genModels: () => request<{ items: GenModel[] }>('GET', '/gen/models').then((r) => r.items),
};

export const errorText = (err: unknown) => (err instanceof Error ? err.message : String(err));
