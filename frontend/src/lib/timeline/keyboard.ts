// The timeline's keys, in one table that both handles the key and lists it in the shortcuts sheet. Play, shuttle and
// frame steps belong to the player (player/keys.ts).

export type Command =
  | 'blade'
  | 'lift'
  | 'rippleDelete'
  | 'trimHead'
  | 'trimTail'
  | 'rippleTrimHead'
  | 'rippleTrimTail'
  | 'toggleLink'
  | 'markIn'
  | 'markOut'
  | 'clearRange'
  | 'insert'
  | 'overwrite'
  | 'append'
  | 'addMarker'
  | 'nextMarker'
  | 'previousMarker'
  | 'toolSelect'
  | 'toolRipple'
  | 'toolRoll'
  | 'toolSlip'
  | 'toolSlide'
  | 'toggleSnap'
  | 'zoomIn'
  | 'zoomOut'
  | 'cancel'
  | 'undo'
  | 'redo'
  | 'shortcuts';

export type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

export interface Shortcut {
  /** As `formatKey` spells them; `ctrl` stands for Ctrl or Cmd, and a combo with `shift` needs Shift held. */
  keys: string[];
  label: string;
  group: 'Tools' | 'Edit' | 'Marks and placing' | 'View';
}

interface Binding extends Shortcut {
  command: Command;
  /** False: only without Shift, where Shift and the key is another command. Absent: either way. */
  shift?: false;
}

// Premiere Pro's keys where it has one, so an editor's hands already know them: the tools, C and Ctrl+K to cut, Q and
// W to ripple-trim to the playhead, S for snapping, Ctrl+L to link. J, K, L, Space and the arrows belong to the player.
const BINDINGS: Binding[] = [
  { keys: ['v'], command: 'toolSelect', label: 'Select: move clips, trim edges', group: 'Tools' },
  {
    keys: ['b'],
    command: 'toolRipple',
    label: 'Ripple: trim an edge and move what follows',
    group: 'Tools',
  },
  {
    keys: ['n'],
    command: 'toolRoll',
    label: 'Roll: move a cut, nothing else moves',
    group: 'Tools',
  },
  { keys: ['y'], command: 'toolSlip', label: 'Slip: show other footage in place', group: 'Tools' },
  {
    keys: ['u'],
    command: 'toolSlide',
    label: 'Slide: move a clip between its neighbours',
    group: 'Tools',
  },
  { keys: ['c', 'ctrl+k'], command: 'blade', label: 'Split at the playhead', group: 'Edit' },
  {
    keys: ['delete', 'backspace'],
    shift: false,
    command: 'lift',
    label: 'Delete, leaving the gap',
    group: 'Edit',
  },
  {
    keys: ['shift+delete', 'shift+backspace'],
    command: 'rippleDelete',
    label: 'Delete and close up',
    group: 'Edit',
  },
  { keys: ['['], command: 'trimHead', label: 'Trim the start to the playhead', group: 'Edit' },
  { keys: [']'], command: 'trimTail', label: 'Trim the end to the playhead', group: 'Edit' },
  {
    keys: ['q'],
    command: 'rippleTrimHead',
    label: 'Ripple trim the start to the playhead',
    group: 'Edit',
  },
  {
    keys: ['w'],
    command: 'rippleTrimTail',
    label: 'Ripple trim the end to the playhead',
    group: 'Edit',
  },
  {
    keys: ['ctrl+l'],
    command: 'toggleLink',
    label: 'Link or unlink the selected clips',
    group: 'Edit',
  },
  { keys: ['ctrl+z'], shift: false, command: 'undo', label: 'Undo', group: 'Edit' },
  { keys: ['ctrl+shift+z', 'ctrl+y'], command: 'redo', label: 'Redo', group: 'Edit' },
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
  {
    keys: ['m'],
    shift: false,
    command: 'addMarker',
    label: 'Add a marker at the playhead; on a marker, open the list',
    group: 'Marks and placing',
  },
  {
    keys: ['shift+m'],
    command: 'nextMarker',
    label: 'Go to the next marker',
    group: 'Marks and placing',
  },
  {
    keys: ['ctrl+shift+m'],
    command: 'previousMarker',
    label: 'Go to the previous marker',
    group: 'Marks and placing',
  },
  { keys: ['s'], command: 'toggleSnap', label: 'Snapping on or off', group: 'View' },
  { keys: ['=', '+'], command: 'zoomIn', label: 'Zoom in', group: 'View' },
  { keys: ['-'], command: 'zoomOut', label: 'Zoom out', group: 'View' },
  { keys: ['?'], command: 'shortcuts', label: 'Show the keyboard shortcuts', group: 'View' },
];

interface Combo {
  key: string;
  mod: boolean;
  shift: boolean;
}

/** A combo as the tables spell it: the key last, so `+` alone and `ctrl++` both name the plus key. */
function parse(combo: string): Combo {
  const parts = combo.split('+');
  const key = parts.at(-1) || '+';
  return { key, mod: parts.includes('ctrl'), shift: parts.slice(0, -1).includes('shift') };
}

function matches(binding: Binding, combo: Combo, press: KeyPress, key: string): boolean {
  if (combo.key !== key || combo.mod !== (press.ctrlKey || press.metaKey)) return false;
  if (combo.shift) return press.shiftKey;
  return binding.shift === false ? !press.shiftKey : true;
}

export function commandFor(press: KeyPress): Command | null {
  if (press.altKey) return null;
  const key = press.key.toLowerCase();
  const found = BINDINGS.find((b) => b.keys.some((c) => matches(b, parse(c), press, key)));
  return found?.command ?? null;
}

/** What the shortcuts sheet lists for the timeline. */
export const TIMELINE_SHORTCUTS: readonly Shortcut[] = BINDINGS.map(({ keys, label, group }) => ({
  keys,
  label,
  group,
}));
