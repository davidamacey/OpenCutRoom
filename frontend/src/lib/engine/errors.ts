// The one place an engine refusal becomes words for the editor. The engine writes for an agent: its messages name
// schema paths, ids and tool arguments, which mean nothing on screen.
import { ScarletApiError } from '@scarlet/shared';
import { OpError } from '@scarlet/timeline';

/** What the editor shows for a project the engine no longer has; `ErrorState` offers the way back for it. */
export const PROJECT_GONE = 'This project no longer exists.';
export const TRANSCRIPTION_NOT_SET_UP =
  'Transcription is not set up. Add OpenTranscribe in Settings.';

export const lockedMessage = (trackName?: string): string =>
  `${trackName ?? 'That track'} is locked: unlock it to edit its clips.`;

const UNREADABLE = 'That edit can’t be made on this timeline. Nothing was changed.';
/** Their refusals are written for the editor, as sentences; one that names an id is not. */
const COMPOUND_OPS = new Set(['makeCompound', 'breakCompound', 'editCompound']);
const NOT_PUT_BACK =
  'This edit can’t be put back on its own. Use Undo, or ask the assistant to undo it.';

/** By the engine's error code (Scarlet apps/server, and engine/patches for the edit checks). */
const BY_CODE: Record<string, string> = {
  invalid_ops: UNREADABLE,
  validation_error: UNREADABLE,
  source_out_of_range: 'That runs past the end of the footage. Nothing was changed.',
  gain_out_of_range: 'That is louder than the engine allows (+24 dB at most). Nothing was changed.',
  fade_too_long: 'That fade is longer than the clip. Nothing was changed.',
  unknown_effect: 'This engine does not have that effect yet. Nothing was changed.',
  unsupported_projection:
    'This file is not marked as 360° video, so it takes no 360° view. Export it as 360° from the camera maker’s program and add that file.',
  transcript_aligning:
    'The transcript is still being lined up with the sound. Try again in a moment.',
  no_change: 'Nothing to change: the timeline already looks like that.',
  revert_conflict: 'This can’t be undone on its own: a later edit builds on it.',
  needs_scarlet: NOT_PUT_BACK,
  transcription_not_configured: TRANSCRIPTION_NOT_SET_UP,
  internal_error: 'The engine hit a problem. Try again.',
};

/** By the message, for refusals that share a code or arrive as bare text. Checked before the code. */
const BY_TEXT: [RegExp, (found: string, trackName: TrackNames) => string][] = [
  [/^track (\S+) is locked/, (id, trackName) => lockedMessage(trackName(id))],
  [/^project not found/, () => PROJECT_GONE],
  [/^media not found/, () => 'That file is no longer in the project.'],
  [/transcription provider "[^"]*" is not configured/, () => TRANSCRIPTION_NOT_SET_UP],
  [/can’t be put back as it was/, () => NOT_PUT_BACK],
];

export type TrackNames = (trackId: string) => string | undefined;

/**
 * A failure as a sentence for the page: an engine error, one of the timeline's own refusals, or the error text of a
 * failed request. The engine's words stay only where they are already plain.
 */
export function engineError(error: unknown, trackName: TrackNames = () => undefined): string {
  const text =
    typeof error === 'string'
      ? error
      : error && typeof error === 'object' && 'message' in error
        ? String(error.message)
        : '';
  for (const [pattern, say] of BY_TEXT) {
    const found = pattern.exec(text);
    if (found) return say(found[1] ?? '', trackName);
  }
  if (error instanceof OpError)
    return COMPOUND_OPS.has(error.op?.op ?? '') && text.endsWith('.') ? text : UNREADABLE;
  if (error instanceof ScarletApiError && BY_CODE[error.code]) return BY_CODE[error.code]!;
  return text || 'The engine did not answer.';
}
