// The hold-to-talk key, in the same tables as the editor's other keys, so it is listed and can be changed.
import { formatKey, matchKeys, parseCombo, type KeyPress } from '#lib/keys.js';
import { keysOf } from '#lib/timeline/keymap.svelte.js';

export const DICTATE_SHORTCUT = {
  id: 'dictate',
  keys: ['alt+v'],
  label: 'Dictate to the assistant, while held',
  group: 'Assistant',
} as const;

const keys = () => keysOf(DICTATE_SHORTCUT.id, DICTATE_SHORTCUT.keys);

/** Whether a press is the key. In a text box a key without Ctrl, Cmd or Alt is a letter to type. */
export function isDictateKey(press: KeyPress, typing: boolean): boolean {
  const usable = keys().filter((k) => !typing || parseCombo(k).mod || parseCombo(k).alt);
  return matchKeys(press, [{ keys: usable }]) !== null;
}

export const dictateKeyHint = (): string => keys().map(formatKey).join(', ');
