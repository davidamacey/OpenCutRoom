/**
 * The assistant's model providers on cutroom's `/api/assistant` routes, typed from the server's contract
 * (`api/generated`). Keys and tokens are write-only: sent to set, `""` to remove, never returned.
 */
import type {
  AssistantPatch,
  AssistantView,
  CheckRequest,
  LoginAction,
  LoginView,
  ProviderCheck,
} from '#lib/api/generated/index.js';
import { apiRequest } from '#lib/api/http.js';

export type {
  AgentId,
  AssistantPatch,
  AssistantView,
  ClaudeAuth,
  CliId,
  DefaultReason,
  LoginAction,
  LoginView,
  ModelChoice,
  ModelInfo,
  ModelInput,
  ProviderCheck,
  ProviderId,
  SignInKind,
} from '#lib/api/generated/index.js';

export const aiApi = {
  assistant: (refresh = false) =>
    apiRequest<AssistantView>('GET', refresh ? '/assistant?refresh=true' : '/assistant'),
  save: (patch: AssistantPatch) => apiRequest<AssistantView>('PATCH', '/assistant', patch),
  /** Test a provider: with the typed address and key when given, else what is saved. */
  check: (body: CheckRequest) => apiRequest<ProviderCheck>('POST', '/assistant/check', body),
  login: (body: LoginAction) =>
    apiRequest<LoginView | null>('POST', '/assistant/claude-login', body),
};
