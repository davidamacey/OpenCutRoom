/**
 * Keeps the engine's `defaultAgent` (the agent a request runs with when the chat picks none) the same as the default
 * model cutroom chose, so the privacy rule also holds for requests started without a pick.
 */
import { engine } from '#lib/engine/client.js';
import type { AgentId } from './api.js';

export async function syncEngineDefault(agent: AgentId): Promise<void> {
  const { settings } = await engine.settings();
  if (settings.defaultAgent !== agent) await engine.updateSettings({ defaultAgent: agent });
}
