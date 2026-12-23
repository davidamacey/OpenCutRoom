/**
 * The assistant's model providers on cutroom's `/api/assistant` routes. The shapes match the Rust types in
 * `crates/cutroom-engine/src/providers/view.rs`; they are written here until the server's `openapi.json` is generated
 * into the app's API types. Keys and tokens are write-only: sent to set, `""` to remove, never returned.
 */
import type { CheckRequest } from '#lib/api/generated/index.js';
import { apiRequest } from '#lib/api/http.js';

export type ModelInput = 'text' | 'image';
export type AgentId =
  'claude' | 'codex' | 'gemini' | 'opencode' | 'ollama' | 'lmstudio' | 'openrouter' | 'custom';
export type ClaudeAuth = 'subscription' | 'api_key';
export type SignInKind = 'subscription' | 'api_key' | 'other';
export type CliId = 'claude' | 'codex' | 'gemini' | 'opencode';
export type ProviderId = 'claude' | 'anthropic' | 'openrouter' | 'local' | 'ollama' | 'custom';
export type DefaultReason = 'owner' | 'local' | 'cloud' | 'none';

export interface ModelChoice {
  agent: AgentId;
  model?: string;
}

export interface LoginView {
  state: 'waiting' | 'done' | 'failed' | 'cancelled';
  url?: string;
  accepts_code: boolean;
  message?: string;
}

export interface AssistantView {
  claude: {
    installed: boolean;
    version: string | null;
    signed_in: boolean;
    signed_in_with: SignInKind | null;
    plan: string | null;
    uses: ClaudeAuth;
    token_set: boolean;
    login: LoginView | null;
  };
  /** `from_env`: the key in use is `ANTHROPIC_API_KEY` on the server, not one saved here. */
  anthropic: { key_set: boolean; from_env: boolean };
  openrouter: { key_set: boolean; enabled: boolean };
  local: { url: string | null; model: string | null; inputs: ModelInput[]; enabled: boolean };
  ollama: { url: string | null; enabled: boolean };
  custom: { url: string | null; key_set: boolean; enabled: boolean };
  clis: { id: CliId; installed: boolean; version: string | null; bundled: boolean }[];
  default_model: {
    choice: ModelChoice | null;
    reason: DefaultReason;
    owner_choice: ModelChoice | null;
    local: boolean;
    /** The agents set up and ready to be picked, local ones first. */
    options: { agent: AgentId; local: boolean; model: string | null }[];
  };
  desktop: boolean;
}

export interface AssistantPatch {
  claude?: { uses?: ClaudeAuth; token?: string };
  anthropic?: { key?: string };
  openrouter?: { key?: string; enabled?: boolean };
  local?: { url?: string; model?: string; inputs?: ModelInput[]; enabled?: boolean };
  ollama?: { url?: string; enabled?: boolean };
  custom?: { url?: string; key?: string; enabled?: boolean };
  /** `null` clears the owner's pick, so the privacy rule chooses again. */
  default_model?: ModelChoice | null;
}

export interface ModelInfo {
  id: string;
  label: string | null;
  inputs: ModelInput[];
}

export interface ProviderCheck {
  provider: ProviderId;
  configured: boolean;
  reachable: boolean;
  signed_in: boolean | null;
  models: ModelInfo[];
  message: string | null;
}

export type LoginAction =
  { action: 'start' | 'cancel' | 'sign_out' } | { action: 'code'; code: string };

export const aiApi = {
  assistant: (refresh = false) =>
    apiRequest<AssistantView>('GET', refresh ? '/assistant?refresh=true' : '/assistant'),
  save: (patch: AssistantPatch) => apiRequest<AssistantView>('PATCH', '/assistant', patch),
  /** Test a provider: with the typed address and key when given, else what is saved. */
  check: (body: CheckRequest) => apiRequest<ProviderCheck>('POST', '/assistant/check', body),
  login: (body: LoginAction) =>
    apiRequest<LoginView | null>('POST', '/assistant/claude-login', body),
};
