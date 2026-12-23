// Which assistant and model a request goes to: what the engine's hosts offer (`GET /hosts`), resolved as Scarlet's
// web app does. Nothing here names a model: hosts report them, and the shared package says which it recommends.
import {
  AGENT_LABEL,
  agentCapabilities,
  isAgentConfiguredOnHost,
  OPT_IN_PROVIDERS,
  RECOMMENDED_MODELS,
  supportedOptions,
  type AgentHost,
  type AgentId,
  type ModelOptions,
} from '@scarlet/shared';
import type { ChatModel } from '@scarlet/timeline';
import type { ModelChoice } from '#lib/api/generated/index.js';
import { defaultModel } from './defaultModel.svelte.js';

export interface AgentChoice {
  key: string;
  agent: AgentId;
  /** Absent for "whatever the assistant is set to". */
  model?: string;
  label: string;
  efforts: { id: string; label?: string }[];
  profiles: ModelOptions[];
  /** A host says it would use this model when a request names none. */
  hostDefault: boolean;
}

/** Every model a signed-in assistant on an online host offers, once. */
export function agentChoices(hosts: readonly AgentHost[]): AgentChoice[] {
  const choices = new Map<string, AgentChoice>();
  for (const host of hosts) {
    if (!host.online) continue;
    for (const agent of host.agents) {
      if (!isAgentConfiguredOnHost(agent)) continue;
      const unlisted = !agent.models?.length && agentCapabilities(agent.id).unlistedDefault;
      for (const model of unlisted ? [agent.model] : (agent.models ?? [])) {
        const key = `${agent.id}:${model ?? ''}`;
        const choice = choices.get(key) ?? {
          key,
          agent: agent.id,
          model,
          label: agent.modelLabels?.[model ?? ''] ?? model ?? 'Default model',
          efforts: [],
          profiles: [],
          hostDefault: false,
        };
        const options = agent.modelOptions?.[model ?? ''];
        if (options) {
          choice.profiles.push(options);
          for (const effort of options.efforts) {
            if (!choice.efforts.some((e) => e.id === effort.id)) choice.efforts.push(effort);
          }
        }
        choice.hostDefault ||= agent.model === model;
        choices.set(key, choice);
      }
    }
  }
  return [...choices.values()];
}

export const agentLabel = (agent: AgentId): string => AGENT_LABEL[agent];

/**
 * Agents that run on a model this house serves (Ollama, LM Studio, or the custom endpoint cutroom points at the local
 * model server). The privacy rule treats every other agent as a cloud provider.
 */
export const LOCAL_AGENTS: readonly AgentId[] = ['ollama', 'lmstudio', 'custom'];

export const isLocalAgent = (agent: AgentId): boolean => LOCAL_AGENTS.includes(agent);

/**
 * The model named `model` among one agent's choices: the listed id, else, for Claude, the alias in it
 * (`claude-haiku-5-5` is the host's `haiku`). The host's own list says which aliases there are.
 */
function modelChoice(own: readonly AgentChoice[], model: string): AgentChoice | undefined {
  const words = model.split(/[-[\]]/);
  return (
    own.find((c) => c.model === model) ??
    own.find((c) => c.agent === 'claude' && c.model !== undefined && words.includes(c.model))
  );
}

/**
 * The choice for the next request. A project's saved model is used or nothing is: a project pinned to a local model
 * must never silently send its next request to a cloud provider. With nothing pinned, the owner's default (`preferred`)
 * decides, and a cloud default the hosts don't offer is never swapped for another model, which could cost more.
 * With no default either, a local model wins whenever one is set up (plan §1 privacy rule: a cloud model is never the
 * default when a local one is set).
 */
export function selectChoice(
  choices: readonly AgentChoice[],
  pinned: ChatModel | undefined,
  preferred?: ModelChoice
): { choice: AgentChoice | undefined; unavailable: boolean } {
  const missing = { choice: undefined, unavailable: choices.length > 0 };
  if (pinned) {
    const choice = choices.find(
      (c) => c.agent === pinned.agent && (pinned.model === undefined || c.model === pinned.model)
    );
    return choice ? { choice, unavailable: false } : missing;
  }
  let pool = choices;
  if (preferred) {
    pool = choices.filter((c) => c.agent === preferred.agent);
    if (preferred.model) {
      const choice = modelChoice(pool, preferred.model);
      if (choice) return { choice, unavailable: false };
      // Another model on the same local server costs nothing and stays at home; a cloud one is not interchangeable.
      if (!isLocalAgent(preferred.agent)) return missing;
    }
    if (pool.length === 0) return missing;
  }
  const local = pool.filter((c) => isLocalAgent(c.agent));
  if (local.length > 0) {
    return { choice: local.find((c) => c.hostDefault) ?? local[0], unavailable: false };
  }
  const listed = pool.filter((c) => !OPT_IN_PROVIDERS.includes(c.agent));
  const recommended = listed.filter(
    (c) => c.model !== undefined && RECOMMENDED_MODELS[c.agent]?.includes(c.model)
  );
  const choice =
    recommended.find((c) => c.hostDefault) ??
    recommended[0] ??
    listed.find((c) => c.hostDefault) ??
    listed[0] ??
    pool[0];
  return { choice, unavailable: false };
}

/** `selectChoice` with the owner's default. Until that is read, nothing is chosen for an unpinned project. */
export function nextChoice(choices: readonly AgentChoice[], pinned: ChatModel | undefined) {
  if (!pinned && (defaultModel.state === 'loading' || defaultModel.state === 'failed')) {
    return { choice: undefined, unavailable: false };
  }
  return selectChoice(choices, pinned, defaultModel.choice ?? undefined);
}

/** Why `nextChoice` picked nothing, when a model is what is missing. */
export function modelProblem(
  picked: { unavailable: boolean },
  pinned: ChatModel | undefined
): string | undefined {
  if (picked.unavailable) {
    return pinned
      ? 'This project’s model is unavailable.'
      : 'Your default model is not offered by the assistant.';
  }
  if (!pinned && defaultModel.state === 'failed') return 'Your default model could not be read.';
  return undefined;
}

/** What `createTask` and `updateProject` take for a choice; an effort the model doesn't offer is dropped. */
export function runChoiceOf(choice: AgentChoice, effort?: string): ChatModel {
  const supported = supportedOptions(choice.profiles, effort).effort;
  return {
    agent: choice.agent,
    ...(choice.model !== undefined && { model: choice.model }),
    ...(supported !== undefined && { effort: supported }),
  };
}

/**
 * The run for a request started outside the chat (Revise, colour match): the same choice the chat would make for this
 * project, or an error that says why there is none. A pinned model that is gone is never swapped for another.
 */
export function requestRun(hosts: readonly AgentHost[], pinned: ChatModel | undefined): ChatModel {
  const { choice, unavailable } = nextChoice(agentChoices(hosts), pinned);
  if (unavailable) {
    throw new Error(
      pinned
        ? "This project's model is not available. Start it again or pick another in the chat."
        : 'Your default model is not offered by the assistant. Choose a model in the chat.'
    );
  }
  if (!choice && !pinned && defaultModel.state !== 'idle' && defaultModel.state !== 'ready') {
    throw new Error(
      'Your default model could not be read. Try again, or choose a model in the chat.'
    );
  }
  if (!choice) throw new Error('No assistant is available. Set one up in Settings.');
  return runChoiceOf(choice, pinned?.effort);
}
