/**
 * Context and compaction sizes on the settings page: what a model of the local server has saved, what the server
 * reports for it, and the change each card sends. A size nobody gave is left empty: it is unknown, not guessed.
 */
import type { AssistantPatch, AssistantView, ModelInfo, ModelInput } from './api.js';

/** The least size Claude Code compacts at, and the most any model holds (the server's own bounds). */
export const LEAST_COMPACT_TOKENS = 100_000;
const MOST_TOKENS = 10_000_000;

/** What is wrong with a typed number of tokens; empty when it can be sent. */
export function tokensError(text: string, least = 1): string {
  const typed = text.trim();
  if (!typed) return '';
  const tokens = Number(typed);
  if (/^\d+$/.test(typed) && tokens >= least && tokens <= MOST_TOKENS) return '';
  const range = least > 1 ? `at least ${least}` : 'above 0';
  return `Give a whole number of tokens, ${range}, or leave it empty.`;
}

const asText = (tokens: number | null | undefined) => (tokens ? String(tokens) : '');

export interface LocalDraft {
  url: string;
  model: string;
  compact: string;
  /** These follow the saved or reported value until they are touched. */
  context?: string;
  images?: boolean;
  audio?: boolean;
}

/** What is saved for the model the card names: its own, else the server's. A new address keeps no sizes. */
function savedLimits(view: AssistantView, draft: LocalDraft) {
  const moved = draft.url.trim() !== (view.local.url ?? '');
  const own = moved ? undefined : view.local.models[draft.model.trim()];
  const inputs = own?.inputs ?? view.local.inputs;
  return {
    context: moved ? '' : asText(own?.context_tokens ?? view.local.context_tokens),
    images: inputs.includes('image'),
    audio: inputs.includes('audio'),
  };
}

/** The length the server reports for the named model, or for its only one when none is named. */
export function reportedContext(model: string, listed: ModelInfo[]): number | undefined {
  const name = model.trim();
  const found = name ? listed.find((m) => m.id === name) : listed.length === 1 ? listed[0] : null;
  return found?.context_tokens ?? undefined;
}

/** What the local card's size and input fields show. */
export function localFields(view: AssistantView, draft: LocalDraft, listed: ModelInfo[]) {
  const saved = savedLimits(view, draft);
  return {
    context: draft.context ?? (saved.context || asText(reportedContext(draft.model, listed))),
    images: draft.images ?? saved.images,
    audio: draft.audio ?? saved.audio,
  };
}

/** The sizes and inputs the local card changes: the named model's own, else the server's. */
export function localLimitsPatch(view: AssistantView, draft: LocalDraft, listed: ModelInfo[]) {
  const saved = savedLimits(view, draft);
  const shown = localFields(view, draft, listed);
  const name = draft.model.trim();
  const own: { context_tokens?: number; inputs?: ModelInput[] } = {};
  if (shown.context.trim() !== saved.context) own.context_tokens = Number(shown.context.trim());
  if (shown.images !== saved.images || shown.audio !== saved.audio) {
    own.inputs = ['text'];
    if (shown.images) own.inputs.push('image');
    if (shown.audio) own.inputs.push('audio');
  }
  const out: Record<string, unknown> = {};
  if (draft.compact.trim() !== asText(view.local.compact_tokens)) {
    out.compact_tokens = Number(draft.compact.trim());
  }
  if (!name) return Object.assign(out, own);
  if (Object.keys(own).length) out.models = { [name]: own };
  // Cleared, the model's length is unknown: the server's size would otherwise come back.
  if (own.context_tokens === 0 && view.local.context_tokens) out.context_tokens = 0;
  return out;
}

export interface CompactionDraft {
  compact?: string;
  haikuAtStep?: boolean;
}

/** What the Claude card's compaction fields show. */
export function compactionFields(view: AssistantView, draft: CompactionDraft) {
  return {
    compact: draft.compact ?? asText(view.claude.compact_tokens),
    haikuAtStep: draft.haikuAtStep ?? view.claude.haiku_compaction === 'price_step',
  };
}

/** The change to when Claude's sessions are compacted; `null` when nothing changed. */
export function compactionPatch(
  view: AssistantView,
  draft: CompactionDraft
): AssistantPatch | null {
  const shown = compactionFields(view, draft);
  const saved = compactionFields(view, {});
  const claude: NonNullable<AssistantPatch['claude']> = {};
  if (shown.compact.trim() !== saved.compact) claude.compact_tokens = Number(shown.compact.trim());
  if (shown.haikuAtStep !== saved.haikuAtStep) {
    claude.haiku_compaction = shown.haikuAtStep ? 'price_step' : 'default';
  }
  return Object.keys(claude).length ? { claude } : null;
}
