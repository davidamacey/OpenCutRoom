// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { comboOf } from '#lib/keys.js';
import { playerCommand } from '#lib/player/keys.js';
import { commandFor, keyHint, type KeyPress } from './keyboard';
import {
  applyPreset,
  presetNow,
  PRESETS,
  rebind,
  resetAll,
  resetKey,
  shortcutGroups,
} from './shortcutGroups';

const press = (key: string, mods: Partial<KeyPress> = {}): KeyPress => ({
  key,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
});
const items = () => shortcutGroups().flatMap((g) => g.items);
const keysFor = (id: string) => items().find((i) => i.id === id)!.keys;

afterEach(resetAll);

describe('changing a shortcut', () => {
  it('moves the command to the new key, everywhere it is named, and keeps it in the browser', () => {
    expect(rebind('blade', 'h')).toBeNull();
    expect(commandFor(press('h'))).toBe('blade');
    expect(commandFor(press('c'))).toBeNull();
    expect(keyHint('blade')).toBe('H');
    expect(JSON.parse(localStorage.getItem('cutroom.keys')!)).toEqual({ blade: ['h'] });
    expect(resetKey('blade')).toBeNull();
    expect(commandFor(press('c'))).toBe('blade');
  });

  it('changes a player key too', () => {
    expect(rebind('toggle', 'p')).toBeNull();
    expect(playerCommand(press('p'))).toBe('toggle');
    expect(playerCommand(press(' '))).toBeNull();
  });

  it('refuses a key another command has, naming it, and changes nothing', () => {
    expect(rebind('blade', 'v')).toBe('V is already “Select: move clips, trim edges”.');
    expect(rebind('blade', 'j')).toContain('Play backwards');
    expect(rebind('blade', 'shift+j')).toContain('Play backwards');
    expect(commandFor(press('c'))).toBe('blade');
    expect(localStorage.getItem('cutroom.keys')).toBeNull();
  });

  it('lets Shift with a key be another command beside the key alone', () => {
    expect(rebind('blade', 'shift+n')).toBeNull();
    expect(commandFor(press('N', { shiftKey: true }))).toBe('blade');
    expect(commandFor(press('n'))).toBe('toggleSnap');
  });

  it('refuses the keys the page keeps for itself', () => {
    for (const key of ['escape', 'tab', 'enter', '3']) {
      expect(rebind('blade', key), key).toContain('kept');
    }
    expect(rebind('cancel', 'h')).toContain('can’t be changed');
  });

  it('refuses a reset onto a key since given away', () => {
    rebind('blade', 'h');
    rebind('toggleSnap', 'c');
    expect(resetKey('blade')).toContain('Snapping');
    expect(keysFor('blade')).toEqual(['h']);
  });
});

describe('presets', () => {
  it.each(PRESETS.map((p) => [p.name, p.id]))('%s gives no key to two commands', (_, id) => {
    applyPreset(id);
    const all = items().flatMap((i) => i.keys);
    expect(all.filter((k, i) => all.indexOf(k) !== i)).toEqual([]);
    expect(presetNow()).toBe(id);
  });

  it('takes Final Cut Pro’s keys', () => {
    applyPreset('finalCut');
    expect(commandFor(press('Backspace'))).toBe('rippleDelete');
    expect(commandFor(press('Delete', { shiftKey: true }))).toBe('lift');
    expect(commandFor(press('w'))).toBe('insert');
    expect(commandFor(press('d'))).toBe('overwrite');
    expect(commandFor(press('“', { altKey: true, code: 'BracketLeft' }))).toBe('rippleTrimHead');
    rebind('blade', 'h');
    expect(presetNow()).toBe('custom');
  });

  it('takes DaVinci Resolve’s keys', () => {
    applyPreset('resolve');
    expect(commandFor(press('Backspace'))).toBe('lift');
    expect(commandFor(press('Backspace', { shiftKey: true }))).toBe('rippleDelete');
    expect(commandFor(press('F9'))).toBe('insert');
    expect(commandFor(press('{', { shiftKey: true, code: 'BracketLeft' }))).toBe('trimHead');
    expect(commandFor(press('ArrowDown', { shiftKey: true }))).toBe('nextMarker');
    expect(commandFor(press('ArrowDown'))).toBe('nextEdit');
  });
});

describe('comboOf', () => {
  it('spells a press as the tables do', () => {
    expect(comboOf(press('K', { shiftKey: true, metaKey: true }))).toBe('ctrl+shift+k');
    expect(comboOf(press('?', { shiftKey: true }))).toBe('?');
    expect(comboOf(press(' '))).toBe('space');
    expect(comboOf(press('{', { shiftKey: true, code: 'BracketLeft' }))).toBe('shift+[');
    expect(comboOf(press('Shift', { shiftKey: true }))).toBeNull();
  });
});
