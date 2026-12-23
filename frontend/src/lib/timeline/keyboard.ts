// The timeline's keys, in one table that both handles the key and lists it in the shortcuts sheet. Play, shuttle and
// frame steps belong to the player (player/keys.ts).

export type Command =
  | 'blade'
  | 'lift'
  | 'rippleDelete'
  | 'markIn'
  | 'markOut'
  | 'clearRange'
  | 'insert'
  | 'overwrite'
  | 'append'
  | 'toggleSnap'
  | 'zoomIn'
  | 'zoomOut'
  | 'cancel'
  | 'undo'
  | 'redo'
  | 'shortcuts';

export type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

export interface Shortcut {
  /** As `formatKey` spells them; `ctrl` stands for Ctrl or Cmd. */
  keys: string[];
  label: string;
  group: 'Edit' | 'Marks and placing' | 'View';
}

interface Binding extends Shortcut {
  command: Command;
  /** Ctrl or Cmd held. */
  mod?: boolean;
  /** Absent: either way. */
  shift?: boolean;
}

const BINDINGS: Binding[] = [
  { keys: ['b'], command: 'blade', label: 'Split at the playhead', group: 'Edit' },
  {
    keys: ['delete', 'backspace'],
    shift: false,
    command: 'lift',
    label: 'Delete, leaving the gap',
    group: 'Edit',
  },
  {
    keys: ['shift+delete', 'shift+backspace'],
    shift: true,
    command: 'rippleDelete',
    label: 'Delete and close up',
    group: 'Edit',
  },
  { keys: ['ctrl+z'], mod: true, shift: false, command: 'undo', label: 'Undo', group: 'Edit' },
  {
    keys: ['ctrl+shift+z', 'ctrl+y'],
    mod: true,
    command: 'redo',
    label: 'Redo',
    group: 'Edit',
  },
  {
    keys: ['escape'],
    command: 'cancel',
    label: 'Cancel a drag, else clear the selection',
    group: 'Edit',
  },
  {
    keys: ['i'],
    command: 'markIn',
    label: 'Mark in (on the source while it is open)',
    group: 'Marks and placing',
  },
  {
    keys: ['o'],
    command: 'markOut',
    label: 'Mark out (on the source while it is open)',
    group: 'Marks and placing',
  },
  { keys: ['x'], command: 'clearRange', label: 'Clear the marks', group: 'Marks and placing' },
  {
    keys: [','],
    command: 'insert',
    label: 'Insert the source at the playhead, pushing the rest later',
    group: 'Marks and placing',
  },
  {
    keys: ['.'],
    command: 'overwrite',
    label: 'Overwrite at the playhead',
    group: 'Marks and placing',
  },
  {
    keys: ['e'],
    command: 'append',
    label: 'Append the source to the end of its track',
    group: 'Marks and placing',
  },
  { keys: ['n'], command: 'toggleSnap', label: 'Snapping on or off', group: 'View' },
  { keys: ['=', '+'], command: 'zoomIn', label: 'Zoom in', group: 'View' },
  { keys: ['-'], command: 'zoomOut', label: 'Zoom out', group: 'View' },
  { keys: ['?'], command: 'shortcuts', label: 'Show the keyboard shortcuts', group: 'View' },
];

/** The key a binding entry names, without its modifiers. */
const bareKey = (combo: string): string => combo.split('+').filter(Boolean).at(-1) ?? '+';

export function commandFor(press: KeyPress): Command | null {
  if (press.altKey) return null;
  const key = press.key.toLowerCase();
  const mod = press.ctrlKey || press.metaKey;
  const found = BINDINGS.find(
    (b) =>
      !!b.mod === mod &&
      (b.shift === undefined || b.shift === press.shiftKey) &&
      b.keys.some((combo) => bareKey(combo) === key)
  );
  return found?.command ?? null;
}

/** What the shortcuts sheet lists for the timeline. */
export const TIMELINE_SHORTCUTS: readonly Shortcut[] = BINDINGS.map(({ keys, label, group }) => ({
  keys,
  label,
  group,
}));
