import { describe, expect, it } from 'vitest';
import { commandFor, type KeyPress } from './keyboard';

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
    expect(commandFor(press('b'))).toBe('blade');
    expect(commandFor(press('Delete'))).toBe('lift');
    expect(commandFor(press('Backspace', { shiftKey: true }))).toBe('rippleDelete');
    expect(commandFor(press('i'))).toBe('markIn');
    expect(commandFor(press('O', { shiftKey: true }))).toBe('markOut');
    expect(commandFor(press('n'))).toBe('toggleSnap');
    expect(commandFor(press('='))).toBe('zoomIn');
    expect(commandFor(press('-'))).toBe('zoomOut');
    expect(commandFor(press('Escape'))).toBe('cancel');
  });

  it('maps undo and redo on Ctrl and Cmd', () => {
    expect(commandFor(press('z', { ctrlKey: true }))).toBe('undo');
    expect(commandFor(press('Z', { metaKey: true, shiftKey: true }))).toBe('redo');
    expect(commandFor(press('y', { ctrlKey: true }))).toBe('redo');
  });

  it('leaves other shortcuts and the player keys alone', () => {
    expect(commandFor(press('b', { ctrlKey: true }))).toBeNull();
    expect(commandFor(press('i', { altKey: true }))).toBeNull();
    for (const key of [' ', 'j', 'k', 'l', 'ArrowLeft']) expect(commandFor(press(key))).toBeNull();
  });
});
