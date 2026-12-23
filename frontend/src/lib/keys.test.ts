// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { formatKey, typingTarget } from './keys';

describe('formatKey', () => {
  it('spells keys as they are printed on a keyboard', () => {
    expect(formatKey('l')).toBe('L');
    expect(formatKey('space')).toBe('Space');
    expect(formatKey('ctrl+z')).toBe('Ctrl+Z');
    expect(formatKey('[')).toBe('[');
  });
});

describe('typingTarget', () => {
  it('is true inside fields and dialogs, false on the page', () => {
    document.body.innerHTML =
      '<input id="a" /><dialog><button id="b">x</button></dialog><button id="c">y</button>';
    const at = (id: string) => typingTarget(document.getElementById(id));
    expect([at('a'), at('b'), at('c')]).toEqual([true, true, false]);
  });
});
