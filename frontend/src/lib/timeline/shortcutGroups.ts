// Every key the editor takes, grouped as the shortcuts sheet shows them. The user guide's table is checked against it.
import { PLAYER_SHORTCUTS } from '#lib/player/keys.js';
import { TIMELINE_SHORTCUTS, type Shortcut } from './keyboard';

export interface ShortcutGroup {
  title: string;
  items: readonly Pick<Shortcut, 'keys' | 'label'>[];
}

export const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  { title: 'Playing', items: PLAYER_SHORTCUTS },
  ...(['Tools', 'Edit', 'Moving around', 'Marks and placing', 'View'] as const).map((group) => ({
    title: group,
    items: TIMELINE_SHORTCUTS.filter((s) => s.group === group),
  })),
];
