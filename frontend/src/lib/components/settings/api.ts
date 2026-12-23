/** The cutroom routes the settings page calls, typed from the server's contract (`api/generated`). */
import type {
  ServiceCheck,
  SettingsPatch,
  SettingsView as Settings,
  StatusView,
  SuiteCheckRequest,
  SuiteService as SuiteId,
} from '#lib/api/generated/index.js';
import { apiRequest } from '#lib/api/http.js';

export type { ServiceStatus } from '#lib/api/generated/index.js';
export type { Settings, SettingsPatch, SuiteId };
/** `/status` as the page keeps it: empty until it has been read. */
export type Status = Partial<Pick<StatusView, 'version' | 'suite'>>;

export const settingsApi = {
  status: () => apiRequest<Status>('GET', '/status'),
  settings: () => apiRequest<Settings>('GET', '/settings'),
  saveSettings: (patch: SettingsPatch) => apiRequest<Settings>('PATCH', '/settings', patch),
  /** Test a suite connection with the typed values, else what is saved. */
  check: (body: SuiteCheckRequest) => apiRequest<ServiceCheck>('POST', '/settings/check', body),
};
