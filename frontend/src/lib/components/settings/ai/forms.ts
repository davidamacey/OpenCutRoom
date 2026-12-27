/**
 * Form state for the AI settings: what each provider card shows, the draft a card edits, the patch a draft sends
 * (only what changed; keys only when typed), and the words for a test result. The rules themselves (address form,
 * key safety, the privacy default) are the server's; these only shape the page.
 */
import type {
  AssistantPatch,
  AssistantView,
  ModelChoice,
  ModelInfo,
  ProviderCheck,
} from './api.js';
import { localLimitsPatch } from './limits.js';

export type CardId = 'local' | 'ollama' | 'openrouter' | 'custom';

export interface CardSpec {
  id: CardId;
  title: string;
  blurb: string;
  /** The model runs on the owner's own hardware or network. */
  local: boolean;
  url?: { label: string; placeholder: string };
  key?: boolean;
  model?: boolean;
  inputs?: boolean;
}

export const PROVIDER_CARDS: CardSpec[] = [
  {
    id: 'local',
    title: 'Local model',
    blurb:
      'A model on your own hardware with an Anthropic-style API, for example vLLM. Nothing sent to it leaves your network.',
    local: true,
    url: { label: 'Address', placeholder: 'http://gpu-box:8000' },
    model: true,
    inputs: true,
  },
  {
    id: 'ollama',
    title: 'Ollama',
    blurb: 'Models served by Ollama. Leave the address empty to use Ollama on this computer.',
    local: true,
    url: { label: 'Address', placeholder: 'http://127.0.0.1:11434' },
  },
  {
    id: 'openrouter',
    title: 'OpenRouter',
    blurb:
      'Hosted models from many makers, billed by OpenRouter. What the assistant looks at is sent there.',
    local: false,
    key: true,
  },
  {
    id: 'custom',
    title: 'Custom endpoint',
    blurb:
      'Any server or gateway that speaks the Anthropic API. A key is sent only to an https address or this computer.',
    local: false,
    url: { label: 'Address', placeholder: 'https://gateway.example.com' },
    key: true,
  },
];

export interface ProviderDraft {
  url: string;
  key: string;
  removeKey: boolean;
  model: string;
  /** The local model's compaction size as typed. */
  compact: string;
  /** The local model's context and inputs: they follow the saved or reported value until touched. */
  context?: string;
  images?: boolean;
  audio?: boolean;
  enabled: boolean;
}

/** What the card shows now, from the saved settings. Keys always start empty. */
export function providerDraft(view: AssistantView, id: CardId): ProviderDraft {
  const base = { url: '', key: '', removeKey: false, model: '', compact: '' };
  switch (id) {
    case 'local':
      return {
        ...base,
        url: view.local.url ?? '',
        model: view.local.model ?? '',
        compact: view.local.compact_tokens ? String(view.local.compact_tokens) : '',
        enabled: view.local.enabled,
      };
    case 'ollama':
      return { ...base, url: view.ollama.url ?? '', enabled: view.ollama.enabled };
    case 'openrouter':
      return { ...base, enabled: view.openrouter.enabled };
    case 'custom':
      return { ...base, url: view.custom.url ?? '', enabled: view.custom.enabled };
  }
}

/** Whether a key is saved for the card. */
export function keySet(view: AssistantView, id: CardId): boolean {
  if (id === 'openrouter') return view.openrouter.key_set;
  if (id === 'custom') return view.custom.key_set;
  return false;
}

function keyChange(draft: ProviderDraft): { key?: string } {
  if (draft.removeKey) return { key: '' };
  return draft.key.trim() ? { key: draft.key.trim() } : {};
}

/** The typed values a test should use in place of the saved ones; empty when the card holds what is saved. */
export function typedValues(
  view: AssistantView,
  id: CardId,
  draft: ProviderDraft
): { url?: string; key?: string } {
  const url = draft.url.trim();
  return {
    ...(url !== providerDraft(view, id).url && { url }),
    ...((id === 'openrouter' || id === 'custom') && keyChange(draft)),
  };
}

/** Whether there is enough on the card to test. Ollama needs nothing: no address means this computer. */
export function testable(view: AssistantView, id: CardId, draft: ProviderDraft): boolean {
  switch (id) {
    case 'ollama':
      return true;
    case 'openrouter':
      return !!draft.key.trim() || (view.openrouter.key_set && !draft.removeKey);
    case 'local':
    case 'custom':
      return !!draft.url.trim();
  }
}

/** The change a card sends: only the fields that differ from what is saved. */
export function providerPatch(
  view: AssistantView,
  id: CardId,
  draft: ProviderDraft,
  listed: ModelInfo[] = []
): AssistantPatch {
  const saved = providerDraft(view, id);
  const url = draft.url.trim();
  const out: Record<string, unknown> = {};
  if (url !== saved.url) out.url = url;
  if (draft.enabled !== saved.enabled) out.enabled = draft.enabled;
  if (id === 'openrouter' || id === 'custom') Object.assign(out, keyChange(draft));
  if (id === 'local') {
    if (draft.model.trim() !== saved.model) out.model = draft.model.trim();
    Object.assign(out, localLimitsPatch(view, draft, listed));
  }
  return Object.keys(out).length ? { [id]: out } : {};
}

export type Tone = 'ok' | 'warn' | 'down' | 'off';

export interface Chip {
  tone: Tone;
  label: string;
}

export const TONE_CLASS: Record<Tone, string> = {
  ok: 'chip-success',
  warn: 'chip-warn',
  down: 'chip-danger',
  off: '',
};

/** The status chip of a provider from its last test. */
export function checkChip(check: ProviderCheck | undefined, configured: boolean): Chip {
  if (!configured) return { tone: 'off', label: 'Not set up' };
  if (!check) return { tone: 'off', label: 'Not tested' };
  if (!check.reachable) return { tone: 'down', label: 'Unreachable' };
  if (check.signed_in === false) return { tone: 'down', label: 'Key refused' };
  if (!check.models.length) return { tone: 'warn', label: 'No models' };
  return { tone: 'ok', label: 'Connected' };
}

/** “3 models: a, b, c”, at most `shown` names. */
export function modelSummary(check: ProviderCheck | undefined, shown = 4): string {
  const models = check?.models ?? [];
  if (!models.length) return '';
  const names = models.slice(0, shown).map((m) => m.label ?? m.id);
  const more = models.length > shown ? ` and ${models.length - shown} more` : '';
  const noun = models.length === 1 ? 'model' : 'models';
  return `${models.length} ${noun}: ${names.join(', ')}${more}`;
}

/** Whether the card is set up enough to test. */
export function configured(view: AssistantView, id: CardId): boolean {
  switch (id) {
    case 'local':
      return !!view.local.url;
    case 'ollama':
      return view.ollama.enabled;
    case 'openrouter':
      return view.openrouter.key_set;
    case 'custom':
      return !!view.custom.url;
  }
}

/** Claude Code's chip. */
export function claudeChip(view: AssistantView): Chip {
  const c = view.claude;
  if (!c.installed) return { tone: 'down', label: 'Not installed' };
  if (c.uses === 'api_key') {
    return view.anthropic.key_set
      ? { tone: 'ok', label: 'Uses the API key' }
      : { tone: 'warn', label: 'No API key' };
  }
  if (c.signed_in) return { tone: 'ok', label: c.plan ? `Signed in, ${c.plan}` : 'Signed in' };
  if (c.token_set) return { tone: 'warn', label: 'Token saved, not confirmed' };
  return { tone: 'off', label: 'Not signed in' };
}

/** A choice as one select value: `agent` or `agent:model`. */
export function choiceKey(choice: ModelChoice | null | undefined): string {
  if (!choice) return '';
  return choice.model ? `${choice.agent}:${choice.model}` : choice.agent;
}

/** The choice a select value stands for; `null` for automatic. */
export function parseChoiceKey(key: string): ModelChoice | null {
  if (!key) return null;
  const at = key.indexOf(':');
  if (at < 0) return { agent: key as ModelChoice['agent'] };
  return { agent: key.slice(0, at) as ModelChoice['agent'], model: key.slice(at + 1) };
}

/** Why the default is what it is, in a sentence. */
export function defaultReasonText(view: AssistantView): string {
  const d = view.default_model;
  switch (d.reason) {
    case 'owner':
      return d.local
        ? 'You picked this model. It runs on your own hardware.'
        : 'You picked this cloud model. What the assistant looks at is sent to its provider.';
    case 'local':
      return 'A local model is set up, so it is the default and footage stays on your network.';
    case 'cloud':
      return 'Only a cloud model is set up, so it is the default.';
    case 'none':
      return 'No model is set up yet. Sign in to Claude or add a local model below.';
  }
}
