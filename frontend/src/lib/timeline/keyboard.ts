// The timeline's keys, in one table that both handles the key and lists it in the shortcuts sheet; the editor can
// change them (keymap). Play, shuttle and
// frame steps belong to the player (player/keys.ts).
import { formatKey, matchKeys, type KeyPress } from '#lib/keys.js';
import { keysOf } from './keymap.svelte';

export type { KeyPress };

export type Command =
  | 'blade'
  | 'lift'
  | 'rippleDelete'
  | 'trimHead'
  | 'trimTail'
  | 'rippleTrimHead'
  | 'rippleTrimTail'
  | 'toggleLink'
  | 'makeCompound'
  | 'openCompound'
  | 'closeCompound'
  | 'breakCompound'
  | 'markIn'
  | 'markOut'
  | 'markClip'
  | 'clearRange'
  | 'matchFrame'
  | 'insert'
  | 'overwrite'
  | 'append'
  | 'addMarker'
  | 'nextMarker'
  | 'previousMarker'
  | 'previousEdit'
  | 'nextEdit'
  | 'goToTimecode'
  | 'toolSelect'
  | 'toolBlade'
  | 'toolRipple'
  | 'toolRoll'
  | 'toolSlip'
  | 'toolSlide'
  | 'toggleSnap'
  | 'toggleSkim'
  | 'fit'
  | 'zoomIn'
  | 'zoomOut'
  | 'cancel'
  | 'undo'
  | 'redo'
  | 'shortcuts';

export interface Shortcut {
  /**
   * As `formatKey` spells them; `ctrl` stands for Ctrl or Cmd, `alt` for Alt or Option, and a combo with `shift` needs
   * Shift held.
   */
  keys: string[];
  label: string;
  group: 'Tools' | 'Edit' | 'Moving around' | 'Marks and placing' | 'View';
}

interface Binding extends Shortcut {
  command: Command;
  /** False: only without Shift, where Shift and the key is another command. Absent: either way. */
  shift?: false;
}

// Final Cut Pro's keys (https://support.apple.com/guide/final-cut-pro/keyboard-shortcuts-ver90ba5929/mac), with the
// Premiere keys kept where Final Cut has no such tool or command: V, Y and U, C and Ctrl+K, Q and W, E, [ and ].
// J, K, L, Space, Left and Right belong to the player.
const BINDINGS: Binding[] = [
  {
    keys: ['v', 'a'],
    command: 'toolSelect',
    label: 'Select: move clips, trim edges',
    group: 'Tools',
  },
  { keys: ['b'], command: 'toolBlade', label: 'Blade: click a clip to split it', group: 'Tools' },
  {
    keys: ['t'],
    shift: false,
    command: 'toolRipple',
    label: 'Ripple: trim an edge and move what follows',
    group: 'Tools',
  },
  {
    keys: ['shift+t'],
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
  {
    keys: ['ctrl+b', 'c', 'ctrl+k'],
    command: 'blade',
    label: 'Split at the playhead',
    group: 'Edit',
  },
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
  {
    keys: ['alt+g'],
    command: 'makeCompound',
    label: 'Make a compound clip of the selected clips',
    group: 'Edit',
  },
  {
    keys: ['ctrl+shift+g'],
    command: 'breakCompound',
    label: 'Take the selected compound clip apart',
    group: 'Edit',
  },
  {
    keys: ['alt+arrowdown'],
    command: 'openCompound',
    label: 'Open the selected compound clip',
    group: 'Edit',
  },
  {
    keys: ['alt+arrowup'],
    command: 'closeCompound',
    label: 'Go back out of a compound clip',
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
    keys: ['arrowup', ';'],
    command: 'previousEdit',
    label: 'Go to the previous edit point',
    group: 'Moving around',
  },
  {
    keys: ['arrowdown', "'"],
    command: 'nextEdit',
    label: 'Go to the next edit point',
    group: 'Moving around',
  },
  {
    keys: ['ctrl+p', '='],
    command: 'goToTimecode',
    label: 'Type a timecode, or + or - to move by that much',
    group: 'Moving around',
  },
  {
    keys: ['shift+m'],
    command: 'nextMarker',
    label: 'Go to the next marker',
    group: 'Moving around',
  },
  {
    keys: ['ctrl+shift+m'],
    command: 'previousMarker',
    label: 'Go to the previous marker',
    group: 'Moving around',
  },
  {
    keys: ['i'],
    command: 'markIn',
    label: 'Mark in (on the source while it has the keys)',
    group: 'Marks and placing',
  },
  {
    keys: ['o'],
    command: 'markOut',
    label: 'Mark out (on the source while it has the keys)',
    group: 'Marks and placing',
  },
  {
    keys: ['x'],
    command: 'markClip',
    label: 'Mark the range of the clip under the playhead',
    group: 'Marks and placing',
  },
  { keys: ['alt+x'], command: 'clearRange', label: 'Clear the marks', group: 'Marks and placing' },
  {
    keys: ['f', 'shift+f'],
    command: 'matchFrame',
    label: 'Match frame: open the source at the frame under the playhead',
    group: 'Marks and placing',
  },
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
    keys: ['s'],
    command: 'toggleSkim',
    label: 'Skimming on or off: the playhead follows the mouse',
    group: 'View',
  },
  { keys: ['n'], command: 'toggleSnap', label: 'Snapping on or off', group: 'View' },
  { keys: ['shift+z'], command: 'fit', label: 'Fit the timeline to the window', group: 'View' },
  { keys: ['+'], command: 'zoomIn', label: 'Zoom in', group: 'View' },
  { keys: ['-'], command: 'zoomOut', label: 'Zoom out', group: 'View' },
  { keys: ['?'], command: 'shortcuts', label: 'Show the keyboard shortcuts', group: 'View' },
];

const effective = () => BINDINGS.map((b) => ({ ...b, keys: keysOf(b.command, b.keys) }));

/** The first key of a command, as `formatKey` reads it. */
export const keyFor = (command: Command): string =>
  effective().find((b) => b.command === command)?.keys[0] ?? '';

/** The first key of a command, as a button's title spells it. */
export const keyHint = (command: Command): string => formatKey(keyFor(command));

export const commandFor = (press: KeyPress): Command | null =>
  matchKeys(press, effective())?.command ?? null;

/** The timeline's commands with their own keys, before any change. */
export const TIMELINE_SHORTCUTS: readonly (Shortcut & { id: Command; shift?: false })[] =
  BINDINGS.map(({ command, keys, label, group, shift }) => ({
    id: command,
    keys,
    label,
    group,
    shift,
  }));
