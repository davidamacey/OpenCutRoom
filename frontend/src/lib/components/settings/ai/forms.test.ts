import { describe, expect, it } from 'vitest';
import type { AssistantView, ProviderCheck } from './api.js';
import {
  checkChip,
  choiceKey,
  claudeChip,
  modelSummary,
  parseChoiceKey,
  providerDraft,
  providerPatch,
} from './forms.js';

function assistantView(over: Partial<AssistantView> = {}): AssistantView {
  return {
    claude: {
      installed: true,
      version: '2.1.318',
      signed_in: false,
      signed_in_with: null,
      plan: null,
      uses: 'subscription',
      token_set: false,
      haiku_compaction: 'default',
      login: null,
    },
    anthropic: { key_set: false, from_env: false },
    openrouter: { key_set: false, enabled: false },
    local: {
      url: 'http://gpu:8000',
      model: null,
      inputs: ['text'],
      enabled: true,
      models: {},
    },
    ollama: { url: null, enabled: false },
    custom: { url: null, key_set: false, enabled: false },
    clis: [{ id: 'claude', installed: true, version: '2.1.318', bundled: true }],
    default_model: {
      choice: { agent: 'lmstudio' },
      reason: 'local',
      owner_choice: null,
      local: true,
      options: [{ agent: 'lmstudio', local: true, model: null }],
    },
    desktop: false,
    ...over,
  };
}

const check = (over: Partial<ProviderCheck>): ProviderCheck => ({
  provider: 'local',
  configured: true,
  reachable: true,
  signed_in: null,
  models: [],
  message: null,
  ...over,
});

describe('provider forms', () => {
  it('sends only what changed', () => {
    const view = assistantView();
    const draft = providerDraft(view, 'local');
    expect(providerPatch(view, 'local', draft)).toEqual({});
    expect(providerPatch(view, 'local', { ...draft, images: true, model: ' glimmer ' })).toEqual({
      local: { model: 'glimmer', models: { glimmer: { inputs: ['text', 'image'] } } },
    });
    expect(providerPatch(view, 'local', { ...draft, url: '' })).toEqual({ local: { url: '' } });
  });

  it("keeps a model's own size and inputs apart from the server's", () => {
    const view = assistantView();
    view.local = {
      ...view.local,
      model: 'large',
      context_tokens: 32768,
      models: { large: { context_tokens: 131072, inputs: ['text', 'image'] } },
    };
    const draft = providerDraft(view, 'local');
    expect(providerPatch(view, 'local', draft)).toEqual({});
    // Cleared, the model is of unknown length: the server's size goes too.
    expect(providerPatch(view, 'local', { ...draft, context: '' })).toEqual({
      local: { context_tokens: 0, models: { large: { context_tokens: 0 } } },
    });
    expect(providerPatch(view, 'local', { ...draft, images: false })).toEqual({
      local: { models: { large: { inputs: ['text'] } } },
    });
    // A new address takes none of the old server's sizes with it.
    expect(providerPatch(view, 'local', { ...draft, url: 'http://other:8000' })).toEqual({
      local: { url: 'http://other:8000' },
    });
  });

  it('sends a key only when typed, and an empty one to remove it', () => {
    const view = assistantView({ openrouter: { key_set: true, enabled: true } });
    const draft = providerDraft(view, 'openrouter');
    expect(draft.key).toBe('');
    expect(providerPatch(view, 'openrouter', draft)).toEqual({});
    expect(providerPatch(view, 'openrouter', { ...draft, key: ' sk-or ' })).toEqual({
      openrouter: { key: 'sk-or' },
    });
    expect(providerPatch(view, 'openrouter', { ...draft, removeKey: true, key: 'x' })).toEqual({
      openrouter: { key: '' },
    });
  });

  it('never sends a key for a provider without one', () => {
    const view = assistantView();
    const draft = { ...providerDraft(view, 'ollama'), key: 'stray' };
    expect(providerPatch(view, 'ollama', draft)).toEqual({});
  });
});

describe('status words', () => {
  it('says what a test found', () => {
    expect(checkChip(undefined, false).label).toBe('Not set up');
    expect(checkChip(undefined, true).label).toBe('Not tested');
    expect(checkChip(check({ reachable: false }), true).tone).toBe('down');
    expect(checkChip(check({ signed_in: false }), true).label).toBe('Key refused');
    expect(checkChip(check({}), true).tone).toBe('warn');
    expect(checkChip(check({ models: [{ id: 'm', label: null, inputs: [] }] }), true).tone).toBe(
      'ok'
    );
  });

  it('summarises a model list', () => {
    const models = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => ({ id, label: null, inputs: [] }));
    expect(modelSummary(check({ models }))).toBe('6 models: a, b, c, d and 2 more');
    expect(modelSummary(check({ models: models.slice(0, 1) }))).toBe('1 model: a');
    expect(modelSummary(undefined)).toBe('');
  });

  it('says how Claude runs', () => {
    expect(claudeChip(assistantView()).label).toBe('Not signed in');
    const signedIn = assistantView();
    signedIn.claude = { ...signedIn.claude, signed_in: true, plan: 'max' };
    expect(claudeChip(signedIn).label).toBe('Signed in, max');
    const keyMode = assistantView();
    keyMode.claude = { ...keyMode.claude, uses: 'api_key' };
    expect(claudeChip(keyMode).tone).toBe('warn');
    const missing = assistantView();
    missing.claude = { ...missing.claude, installed: false };
    expect(claudeChip(missing).tone).toBe('down');
  });

  it('round-trips a default choice through a select value', () => {
    expect(choiceKey(null)).toBe('');
    expect(parseChoiceKey('')).toBeNull();
    expect(parseChoiceKey(choiceKey({ agent: 'claude' }))).toEqual({ agent: 'claude' });
    expect(parseChoiceKey(choiceKey({ agent: 'ollama', model: 'qwen3:32b' }))).toEqual({
      agent: 'ollama',
      model: 'qwen3:32b',
    });
  });
});
