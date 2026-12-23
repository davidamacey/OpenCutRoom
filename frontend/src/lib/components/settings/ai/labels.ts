/** Agent names come from Scarlet; the local model is offered as LM Studio but is the owner's own model here. */
import { AGENT_LABEL } from '@scarlet/shared';
import type { AgentId, ModelChoice } from './api.js';

export function agentLabel(agent: AgentId): string {
  return agent === 'lmstudio' ? 'Local model' : AGENT_LABEL[agent];
}

/** “Local model: glimmer”, or the agent alone when it uses its own default model. */
export function choiceLabel(choice: ModelChoice): string {
  return choice.model ? `${agentLabel(choice.agent)}: ${choice.model}` : agentLabel(choice.agent);
}
