// The player's keys, in one table that both handles the key and lists it in the shortcuts sheet.
import { matchKeys, type KeyPress } from '#lib/keys.js';
import { keysOf } from '#lib/timeline/keymap.svelte.js';

export type PlayerCommand =
  | 'toggle'
  | 'j'
  | 'k'
  | 'l'
  | 'frameBack'
  | 'frameForward'
  | 'secondBack'
  | 'secondForward'
  | 'start'
  | 'end';

interface Binding {
  command: PlayerCommand;
  /** As `formatKey` spells them. */
  keys: string[];
  /** False: only without Shift. */
  shift?: false;
  label: string;
}

const BINDINGS: Binding[] = [
  { command: 'toggle', keys: ['space'], label: 'Play or pause' },
  { command: 'j', keys: ['j'], label: 'Play backwards, faster each press' },
  { command: 'k', keys: ['k'], label: 'Stop' },
  { command: 'l', keys: ['l'], label: 'Play forwards, faster each press' },
  { command: 'frameBack', keys: ['arrowleft'], shift: false, label: 'Back one frame' },
  { command: 'frameForward', keys: ['arrowright'], shift: false, label: 'Forward one frame' },
  { command: 'secondBack', keys: ['shift+arrowleft'], label: 'Back one second' },
  { command: 'secondForward', keys: ['shift+arrowright'], label: 'Forward one second' },
  { command: 'start', keys: ['home'], label: 'Go to the start' },
  { command: 'end', keys: ['end'], label: 'Go to the end' },
];

export const playerCommand = (press: KeyPress): PlayerCommand | null =>
  matchKeys(
    press,
    BINDINGS.map((b) => ({ ...b, keys: keysOf(b.command, b.keys) }))
  )?.command ?? null;

/** The player's commands with their own keys, before any change. */
export const PLAYER_SHORTCUTS: readonly (Binding & { id: PlayerCommand })[] = BINDINGS.map((b) => ({
  ...b,
  id: b.command,
}));
