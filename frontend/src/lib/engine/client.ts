// The engine client for the whole app (contract file: lanes import it, the player-review lane owns it).
// The browser holds no engine token: cutroom's /engine proxy adds it (plan §4; contracts/scarlet.md §0.4).
import { ScarletApiError, ScarletClient } from '@scarlet/shared';
import { sessionFetch } from '#lib/api/http.js';
import { ENGINE_BASE } from '#lib/api/transport.js';

export const engine = new ScarletClient({
  baseUrl: ENGINE_BASE,
  previewFrames: true,
  fetch: sessionFetch,
});

/**
 * Plain words for the engine's edit refusals (engine patches, `POST /api/projects/:id/changes`); the engine's own text
 * stays for the rest. Its text for these names schema paths, which mean nothing to an editor.
 */
const EDIT_REFUSALS: Record<string, string> = {
  invalid_ops: 'The engine could not read that edit. Nothing was changed.',
  source_out_of_range: 'That runs past the end of the footage. Nothing was changed.',
  gain_out_of_range: 'That is louder than the engine allows (+24 dB at most). Nothing was changed.',
  fade_too_long: 'That fade is longer than the clip. Nothing was changed.',
  unknown_effect: 'This engine does not have that effect yet. Nothing was changed.',
  transcript_aligning:
    'The transcript is still being lined up with the sound. Try again in a moment.',
};

/** The engine's error text, or a plain fallback. */
export function engineError(error: unknown): string {
  if (error instanceof ScarletApiError && EDIT_REFUSALS[error.code])
    return EDIT_REFUSALS[error.code]!;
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
