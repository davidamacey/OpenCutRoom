import { describe, expect, it } from 'vitest';
import { PLAYER_SHORTCUTS } from '#lib/player/keys.js';
import { commandFor, keyHint, TIMELINE_SHORTCUTS, type KeyPress } from './keyboard';

const press = (key: string, mods: Partial<KeyPress> = {}): KeyPress => ({
  key,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
  ...mods,
});

describe('commandFor', () => {
  it('maps the editing keys', () => {
    expect(commandFor(press('c'))).toBe('blade');
    expect(commandFor(press('k', { ctrlKey: true }))).toBe('blade');
    expect(commandFor(press('Delete'))).toBe('lift');
    expect(commandFor(press('Backspace', { shiftKey: true }))).toBe('rippleDelete');
    expect(commandFor(press('i'))).toBe('markIn');
    expect(commandFor(press('O', { shiftKey: true }))).toBe('markOut');
    expect(commandFor(press('n'))).toBe('toggleSnap');
    expect(commandFor(press('+', { shiftKey: true }))).toBe('zoomIn');
    expect(commandFor(press('-'))).toBe('zoomOut');
    expect(commandFor(press('Escape'))).toBe('cancel');
  });

  it('maps undo and redo on Ctrl and Cmd', () => {
    expect(commandFor(press('z', { ctrlKey: true }))).toBe('undo');
    expect(commandFor(press('Z', { metaKey: true, shiftKey: true }))).toBe('redo');
    expect(commandFor(press('y', { ctrlKey: true }))).toBe('redo');
  });

  it('leaves other shortcuts and the player keys alone', () => {
    expect(commandFor(press('c', { ctrlKey: true }))).toBeNull();
    expect(commandFor(press('i', { altKey: true }))).toBeNull();
    for (const key of [' ', 'j', 'k', 'l', 'ArrowLeft']) expect(commandFor(press(key))).toBeNull();
  });

  it('maps the manual editing keys: insert, overwrite, append and the shortcuts sheet', () => {
    expect(commandFor(press(','))).toBe('insert');
    expect(commandFor(press('.'))).toBe('overwrite');
    expect(commandFor(press('e'))).toBe('append');
    expect(commandFor(press('?', { shiftKey: true }))).toBe('shortcuts');
  });
});

describe('tools and trims', () => {
  it('picks the drag tool: V or A select, B blade, T ripple, Shift+T roll, Y slip, U slide', () => {
    expect(commandFor(press('v'))).toBe('toolSelect');
    expect(commandFor(press('a'))).toBe('toolSelect');
    expect(commandFor(press('B', { shiftKey: true }))).toBe('toolBlade');
    expect(commandFor(press('t'))).toBe('toolRipple');
    expect(commandFor(press('T', { shiftKey: true }))).toBe('toolRoll');
    expect(commandFor(press('y'))).toBe('toolSlip');
    expect(commandFor(press('u'))).toBe('toolSlide');
  });

  it('splits at the playhead on Ctrl or Cmd with B, as Final Cut does', () => {
    expect(commandFor(press('b', { ctrlKey: true }))).toBe('blade');
    expect(commandFor(press('b', { metaKey: true }))).toBe('blade');
  });

  it('trims to the playhead with [ and ], and ripples with Q and W', () => {
    expect(commandFor(press('['))).toBe('trimHead');
    expect(commandFor(press(']'))).toBe('trimTail');
    expect(commandFor(press('q'))).toBe('rippleTrimHead');
    expect(commandFor(press('w'))).toBe('rippleTrimTail');
  });

  it('links and unlinks on Ctrl or Cmd with L, and leaves L to the player', () => {
    expect(commandFor(press('l', { ctrlKey: true }))).toBe('toggleLink');
    expect(commandFor(press('L', { metaKey: true }))).toBe('toggleLink');
    expect(commandFor(press('l'))).toBeNull();
  });
});

describe('markers (the Premiere Pro keys)', () => {
  it('adds on M, and steps forwards on Shift+M and back with Ctrl or Cmd as well', () => {
    expect(commandFor(press('m'))).toBe('addMarker');
    expect(commandFor(press('M', { shiftKey: true }))).toBe('nextMarker');
    expect(commandFor(press('M', { ctrlKey: true, shiftKey: true }))).toBe('previousMarker');
    expect(commandFor(press('m', { metaKey: true, shiftKey: true }))).toBe('previousMarker');
    // Cmd+M alone minimises the window on macOS.
    expect(commandFor(press('m', { metaKey: true }))).toBeNull();
  });

  it('lists the marker keys in the sheet', () => {
    expect(TIMELINE_SHORTCUTS.flatMap((s) => s.keys)).toEqual(
      expect.arrayContaining(['m', 'shift+m', 'ctrl+shift+m'])
    );
  });
});

describe('the Final Cut keys', () => {
  it('steps between edit points on Up and Down, and on ; and apostrophe', () => {
    expect(commandFor(press('ArrowUp'))).toBe('previousEdit');
    expect(commandFor(press(';'))).toBe('previousEdit');
    expect(commandFor(press('ArrowDown'))).toBe('nextEdit');
    expect(commandFor(press("'"))).toBe('nextEdit');
  });

  it('fits on Shift+Z, skims on S and snaps on N', () => {
    expect(commandFor(press('Z', { shiftKey: true }))).toBe('fit');
    expect(commandFor(press('z'))).toBeNull();
    expect(commandFor(press('s'))).toBe('toggleSkim');
    expect(commandFor(press('n'))).toBe('toggleSnap');
  });

  it('match frames on F and Shift+F', () => {
    expect(commandFor(press('f'))).toBe('matchFrame');
    expect(commandFor(press('F', { shiftKey: true }))).toBe('matchFrame');
    expect(commandFor(press('f', { ctrlKey: true }))).toBeNull();
  });

  it('marks the clip on X, and clears on Alt or Option with X', () => {
    expect(commandFor(press('x'))).toBe('markClip');
    expect(commandFor(press('x', { altKey: true }))).toBe('clearRange');
    // Option changes the character macOS types, so the physical key decides.
    expect(commandFor(press('\u2248', { altKey: true, code: 'KeyX' }))).toBe('clearRange');
    expect(commandFor(press('x', { altKey: true, ctrlKey: true }))).toBeNull();
  });

  it('opens timecode entry on Ctrl+P and on =', () => {
    expect(commandFor(press('p', { ctrlKey: true }))).toBe('goToTimecode');
    expect(commandFor(press('='))).toBe('goToTimecode');
  });

  it('gives a button’s key hint from the same table', () => {
    expect(keyHint('toggleSnap')).toBe('N');
    expect(keyHint('blade')).toBe('Ctrl+B');
    expect(keyHint('clearRange')).toBe('Alt+X');
  });
});

describe('TIMELINE_SHORTCUTS', () => {
  it('takes no key the player takes', () => {
    for (const { keys } of PLAYER_SHORTCUTS) {
      for (const combo of keys) {
        const shift = combo.startsWith('shift+');
        const key = combo === 'space' ? ' ' : combo.replace('shift+', '');
        expect(commandFor(press(key, { shiftKey: shift })), combo).toBeNull();
      }
    }
  });

  it('lists the tool keys in their own group of the sheet', () => {
    const tools = TIMELINE_SHORTCUTS.filter((s) => s.group === 'Tools').flatMap((s) => s.keys);
    expect(tools).toEqual(['v', 'a', 'b', 't', 'shift+t', 'y', 'u']);
  });

  it('lists every key the timeline takes, each once, from the same table', () => {
    const listed = TIMELINE_SHORTCUTS.flatMap((s) => s.keys);
    expect(new Set(listed).size).toBe(listed.length);
    expect(listed).toEqual(
      expect.arrayContaining([
        ',',
        '.',
        'e',
        'i',
        'o',
        'c',
        'ctrl+k',
        'ctrl+z',
        'ctrl+l',
        '[',
        ']',
        'q',
        'w',
        '?',
      ])
    );
  });
});
