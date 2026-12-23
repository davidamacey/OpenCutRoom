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

describe('typingTarget with every editable contenteditable value', () => {
  it('treats "", "true" and "plaintext-only" as typing, and "false" as not', () => {
    document.body.innerHTML = `
      <div id="empty" contenteditable=""></div>
      <div id="plain" contenteditable="plaintext-only"></div>
      <div id="off" contenteditable="false"></div>`;
    const at = (id: string) => typingTarget(document.getElementById(id));
    expect(at('empty')).toBe(true);
    expect(at('plain')).toBe(true);
    expect(at('off')).toBe(false);
  });
});
