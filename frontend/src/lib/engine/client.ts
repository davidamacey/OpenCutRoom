// The engine client for the whole app (contract file: lanes import it, the player-review lane owns it).
// The browser holds no engine token: cutroom's /engine proxy adds it (plan §4; contracts/scarlet.md §0.4).
import { ScarletClient } from '@scarlet/shared';
import { sessionFetch } from '#lib/api/http.js';
import { ENGINE_BASE } from '#lib/api/transport.js';

export const engine = new ScarletClient({
  baseUrl: ENGINE_BASE,
  previewFrames: true,
  fetch: sessionFetch,
});

/** The engine's error text, or a plain fallback. */
export function engineError(error: unknown): string {
  if (
    error &&
    typeof error === 'object' &&
    'message' in error &&
    typeof error.message === 'string'
  ) {
    return error.message;
  }
  return 'The engine did not answer.';
}
