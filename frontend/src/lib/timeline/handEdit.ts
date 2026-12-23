// The editor's own saves, told apart from the assistant's changes. The engine keeps a change record for every save,
// but what the editor did by hand is not theirs to review and starts no chat: it goes into the undo history only.
import type { Change } from '@scarlet/timeline';

/** The reason the editor's saves carry; the engine stores it on the change. */
export const HAND_EDIT = 'Edited by hand.';

/** The reason alone is not enough: a model writes its own reasons, so the change must be a person's and no task's. */
export const isHandEdit = (change: Change): boolean =>
  change.reason === HAND_EDIT && change.author.type === 'human' && !change.taskId;

const SWITCHES = new Set(['locked', 'solo', 'muted', 'hidden']);

/**
 * A save that only set track switches by hand. Lock, solo, mute and hide are a track's state, not an edit: the engine
 * stores them in the timeline's versions, and undo passes over those, as editors leave them out of their history.
 */
export const isTrackSwitch = (change: Change): boolean =>
  isHandEdit(change) &&
  !!change.ops?.length &&
  change.ops.every(
    (op) => op.op === 'updateTrack' && Object.keys(op.patch ?? {}).every((k) => SWITCHES.has(k))
  );
