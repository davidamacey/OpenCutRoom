// The owner's default assistant and model (`GET /api/assistant`, `default_model`): what a new chat starts on. One per
// app, so requests started outside the chat (Revise, colour match) go to the same model.
import type { AssistantView, ModelChoice } from '#lib/api/generated/index.js';

class DefaultModel {
  state = $state<'idle' | 'loading' | 'ready' | 'failed'>('idle');
  /** `null` when the server names none. */
  choice = $state.raw<ModelChoice | null>(null);

  /** `read` fetches the view; it is passed in so that choosing a model needs no browser. */
  async load(read: () => Promise<Pick<AssistantView, 'default_model'>>): Promise<void> {
    if (this.state !== 'ready') this.state = 'loading';
    try {
      const view = await read();
      this.choice = view.default_model.choice ?? null;
      this.state = 'ready';
    } catch {
      // A later read that fails keeps what was read before.
      if (this.state !== 'ready') this.state = 'failed';
    }
  }
}

export const defaultModel = new DefaultModel();
