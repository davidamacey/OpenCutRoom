// The player's keys, in one table that both handles the key and lists it in the shortcuts sheet.
import type { KeyPress, Shortcut } from '#lib/timeline/keyboard.js';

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
  key: string;
  shift?: boolean;
  command: PlayerCommand;
  /** As `formatKey` spells it. */
  shown: string;
  label: string;
}

const BINDINGS: Binding[] = [
  { key: ' ', command: 'toggle', shown: 'space', label: 'Play or pause' },
  { key: 'j', command: 'j', shown: 'j', label: 'Play backwards, faster each press' },
  { key: 'k', command: 'k', shown: 'k', label: 'Stop' },
  { key: 'l', command: 'l', shown: 'l', label: 'Play forwards, faster each press' },
  {
    key: 'arrowleft',
    shift: false,
    command: 'frameBack',
    shown: 'arrowleft',
    label: 'Back one frame',
  },
  {
    key: 'arrowright',
    shift: false,
    command: 'frameForward',
    shown: 'arrowright',
    label: 'Forward one frame',
  },
  {
    key: 'arrowleft',
    shift: true,
    command: 'secondBack',
    shown: 'shift+arrowleft',
    label: 'Back one second',
  },
  {
    key: 'arrowright',
    shift: true,
    command: 'secondForward',
    shown: 'shift+arrowright',
    label: 'Forward one second',
  },
  { key: 'home', command: 'start', shown: 'home', label: 'Go to the start' },
  { key: 'end', command: 'end', shown: 'end', label: 'Go to the end' },
];

export function playerCommand(press: KeyPress): PlayerCommand | null {
  if (press.ctrlKey || press.metaKey || press.altKey) return null;
  const key = press.key.toLowerCase();
  return (
    BINDINGS.find((b) => b.key === key && (b.shift === undefined || b.shift === press.shiftKey))
      ?.command ?? null
  );
}

/** What the shortcuts sheet lists for the player. */
export const PLAYER_SHORTCUTS: readonly Pick<Shortcut, 'keys' | 'label'>[] = BINDINGS.map(
  ({ shown, label }) => ({ keys: [shown], label })
);
