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
 * The choice for the next request. A project's saved model is used or nothing is: a project pinned to a local model
 * must never silently send its next request to a cloud provider. With nothing pinned, a local model wins whenever one
 * is set up (plan §1 privacy rule: a cloud model is never the default when a local one is set); the owner picks a
 * cloud one by pinning it.
 */
export function selectChoice(
  choices: readonly AgentChoice[],
  pinned: ChatModel | undefined
): { choice: AgentChoice | undefined; unavailable: boolean } {
  if (pinned) {
    const choice = choices.find(
      (c) => c.agent === pinned.agent && (pinned.model === undefined || c.model === pinned.model)
    );
    return { choice, unavailable: !choice && choices.length > 0 };
  }
  const local = choices.filter((c) => isLocalAgent(c.agent));
  if (local.length > 0) {
    return { choice: local.find((c) => c.hostDefault) ?? local[0], unavailable: false };
  }
  const listed = choices.filter((c) => !OPT_IN_PROVIDERS.includes(c.agent));
  const recommended = listed.filter(
    (c) => c.model !== undefined && RECOMMENDED_MODELS[c.agent]?.includes(c.model)
  );
  const choice =
    recommended.find((c) => c.hostDefault) ??
    recommended[0] ??
    listed.find((c) => c.hostDefault) ??
    listed[0] ??
    choices[0];
  return { choice, unavailable: false };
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
  const { choice, unavailable } = selectChoice(agentChoices(hosts), pinned);
  if (unavailable) {
    throw new Error(
      "This project's model is not available. Start it again or pick another in the chat."
    );
  }
  if (!choice) throw new Error('No assistant is available. Set one up in Settings.');
  return runChoiceOf(choice, pinned?.effort);
}
