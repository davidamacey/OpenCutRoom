import { describe, expect, it } from 'vitest';
import { PLAYER_SHORTCUTS, playerCommand } from './keys';

const press = (key: string, shiftKey = false) => ({
  key,
  shiftKey,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
});

describe('playerCommand', () => {
  it('maps play, shuttle, frame steps and the ends', () => {
    expect(playerCommand(press(' '))).toBe('toggle');
    expect(['j', 'k', 'L'].map((k) => playerCommand(press(k)))).toEqual(['j', 'k', 'l']);
    expect(playerCommand(press('ArrowLeft'))).toBe('frameBack');
    expect(playerCommand(press('ArrowRight', true))).toBe('secondForward');
    expect(playerCommand(press('Home'))).toBe('start');
    expect(playerCommand(press('End'))).toBe('end');
  });

  it('leaves modified keys and the timeline keys alone', () => {
    expect(playerCommand({ ...press('j'), ctrlKey: true })).toBeNull();
    expect(playerCommand(press('b'))).toBeNull();
  });

  it('lists each key once for the shortcuts sheet', () => {
    const keys = PLAYER_SHORTCUTS.flatMap((s) => s.keys);
    expect(new Set(keys).size).toBe(keys.length);
    expect(keys).toContain('space');
  });
});
