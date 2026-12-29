// Every key the editor takes, grouped as the shortcuts sheet shows them, and changing them: one key to a command,
// presets for other editors' keys, and reset. The user guide's table is checked against the default groups.
import { DICTATE_SHORTCUT } from '#lib/dictation/keys.js';
import { formatKey, parseCombo } from '#lib/keys.js';
import { PLAYER_SHORTCUTS } from '#lib/player/keys.js';
import { TIMELINE_SHORTCUTS } from './keyboard';
import { keymap, keysOf, saveKeymap, type Keymap } from './keymap.svelte';

export interface ShortcutItem {
  id: string;
  keys: readonly string[];
  label: string;
  changed: boolean;
  fixed: boolean;
}

export interface ShortcutGroup {
  title: string;
  items: readonly ShortcutItem[];
}

const ALL = [
  ...PLAYER_SHORTCUTS.map((s) => ({ ...s, group: 'Playing' as const })),
  ...TIMELINE_SHORTCUTS,
  { ...DICTATE_SHORTCUT, shift: undefined },
];
const TITLES = [
  'Playing',
  'Tools',
  'Edit',
  'Moving around',
  'Marks and placing',
  'View',
  'Assistant',
] as const;
/** Escape also closes dialogs and drops a drag, so its command stays. */
const FIXED = new Set(['cancel']);
/** Keys the page uses itself: closing, moving focus, pressing a button, and the cameras' numbers. */
const RESERVED = /^(escape|tab|enter|[1-9])$/;

export const shortcutGroups = (): ShortcutGroup[] =>
  TITLES.map((title) => ({
    title,
    items: ALL.filter((s) => s.group === title).map((s) => ({
      id: s.id,
      label: s.label,
      keys: keysOf(s.id, s.keys),
      changed: s.id in keymap(),
      fixed: FIXED.has(s.id),
    })),
  }));

const playing = (s: (typeof ALL)[number]) => s.group === 'Playing';

/** Why `id` can't take `keys` under `map`, or null when it can. */
function refusal(id: string, keys: readonly string[], map: Keymap): string | null {
  const own = ALL.find((s) => s.id === id)!;
  for (const combo of keys) {
    const mine = parseCombo(combo);
    const other = ALL.find(
      (s) =>
        s.id !== id &&
        (map[s.id] ?? s.keys).some((k) => {
          const theirs = parseCombo(k);
          if (theirs.key !== mine.key || theirs.mod !== mine.mod || theirs.alt !== mine.alt) {
            return false;
          }
          if (theirs.shift === mine.shift) return true;
          // The player and the timeline both hear a press, so one that takes it with Shift too also clashes.
          return playing(s) !== playing(own) && (mine.shift ? s : own).shift !== false;
        })
    );
    if (other) return `${formatKey(combo)} is already “${other.label}”.`;
  }
  return null;
}

/** Give a command this key in place of its own. Returns why not, and changes nothing, when it is refused. */
export function rebind(id: string, combo: string): string | null {
  if (FIXED.has(id)) return 'This key can’t be changed.';
  const { key, mod, alt } = parseCombo(combo);
  if (!mod && !alt && RESERVED.test(key)) return `${formatKey(combo)} is kept for the page.`;
  const next = { ...keymap(), [id]: [combo] };
  const why = refusal(id, [combo], next);
  if (!why) saveKeymap(next);
  return why;
}

export function resetKey(id: string): string | null {
  const next = { ...keymap() };
  delete next[id];
  const why = refusal(id, ALL.find((s) => s.id === id)!.keys, next);
  if (!why) saveKeymap(next);
  return why;
}

export const resetAll = () => saveKeymap({});

// What differs from our own keys, which are Final Cut's in most places.
// Final Cut: https://support.apple.com/guide/final-cut-pro/keyboard-shortcuts-ver90ba5929/mac
// Resolve: https://documents.blackmagicdesign.com/UserManuals/DaVinci-Resolve-15-Keyboard-Shortcuts.pdf
export const PRESETS: readonly { id: string; name: string; keys: Keymap }[] = [
  { id: 'default', name: 'OpenCutRoom', keys: {} },
  {
    id: 'finalCut',
    name: 'Final Cut Pro',
    keys: {
      toolSelect: ['a'],
      blade: ['ctrl+b'],
      lift: ['shift+delete', 'shift+backspace'],
      rippleDelete: ['delete', 'backspace'],
      insert: ['w'],
      overwrite: ['d'],
      append: ['e'],
      rippleTrimHead: ['alt+['],
      rippleTrimTail: ['alt+]'],
      nextMarker: ["ctrl+'"],
      previousMarker: ['ctrl+;'],
      zoomIn: ['ctrl+=', '+'],
      zoomOut: ['ctrl+-', '-'],
    },
  },
  {
    id: 'resolve',
    name: 'DaVinci Resolve',
    keys: {
      toolSelect: ['a'],
      blade: ['ctrl+b', 'ctrl+\\'],
      lift: ['backspace', 'delete'],
      rippleDelete: ['shift+delete', 'shift+backspace'],
      insert: ['f9'],
      overwrite: ['f10'],
      append: ['shift+f12'],
      trimHead: ['shift+['],
      trimTail: ['shift+]'],
      toggleLink: ['ctrl+alt+l'],
      matchFrame: ['f'],
      nextMarker: ['shift+arrowdown'],
      previousMarker: ['shift+arrowup'],
      zoomIn: ['ctrl+=', '+'],
      zoomOut: ['ctrl+-', '-'],
    },
  },
];

export function applyPreset(id: string) {
  const preset = PRESETS.find((p) => p.id === id);
  if (preset) saveKeymap({ ...preset.keys });
}

const spelled = (map: Keymap) => JSON.stringify(Object.entries(map).sort());

/** The preset whose keys are in use, or `custom`. */
export const presetNow = (): string =>
  PRESETS.find((p) => spelled(p.keys) === spelled(keymap()))?.id ?? 'custom';
