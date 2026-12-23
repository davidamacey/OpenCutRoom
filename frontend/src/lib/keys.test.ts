// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { formatKey, timelineKeyTarget, typingTarget } from './keys';

describe('formatKey', () => {
  it('spells keys as they are printed on a keyboard', () => {
    expect(formatKey('l')).toBe('L');
    expect(formatKey('space')).toBe('Space');
    expect(formatKey('ctrl+z')).toBe('Ctrl+Z');
    expect(formatKey('[')).toBe('[');
    expect(formatKey('shift+backspace')).toBe('Shift+Backspace');
    expect(formatKey('home')).toBe('Home');
    expect(formatKey('alt+x')).toBe('Alt+X');
    expect(formatKey('arrowup')).toBe('Up');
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

describe('timelineKeyTarget', () => {
  it('takes keys anywhere on the page but in a field, a dialog or a menu', () => {
    document.body.innerHTML =
      '<section data-timeline-keys><button id="clip">a</button><input id="name" /></section>' +
      '<section aria-label="Media"><button id="file">interview.mp4</button></section>' +
      '<section aria-label="Review"><button id="card">Keep</button></section>' +
      '<div role="menu"><button id="item">Split</button></div>';
    const at = (id: string, key = 'e') => timelineKeyTarget(document.getElementById(id), key);
    expect([at('clip'), at('name'), at('file'), at('card'), at('item')]).toEqual([
      true,
      false,
      true,
      true,
      false,
    ]);
    expect(at('file', '?')).toBe(true);
    expect(timelineKeyTarget(document.body, 'c')).toBe(true);
    expect(timelineKeyTarget(window, 'c')).toBe(true);
  });

  it('leaves Delete, Backspace and Enter to the control that has focus outside the timeline and player', () => {
    document.body.innerHTML =
      '<section data-timeline-keys><button id="clip">a</button></section>' +
      '<section aria-label="Media"><button id="file">interview.mp4</button></section>';
    const at = (id: string, key: string) => timelineKeyTarget(document.getElementById(id), key);
    expect([at('file', 'Delete'), at('file', 'Backspace'), at('file', 'Enter')]).toEqual([
      false,
      false,
      false,
    ]);
    expect([at('clip', 'Delete'), at('clip', 'Backspace')]).toEqual([true, true]);
    expect(timelineKeyTarget(document.body, 'Delete')).toBe(true);
  });

  it('leaves Up and Down to a list that has focus outside the timeline and player, so it still scrolls', () => {
    document.body.innerHTML =
      '<section data-timeline-keys><button id="clip">a</button></section>' +
      '<section aria-label="Transcript"><button id="word">hello</button></section>';
    const at = (id: string, key: string) => timelineKeyTarget(document.getElementById(id), key);
    expect([at('word', 'ArrowUp'), at('word', 'ArrowDown')]).toEqual([false, false]);
    expect([at('clip', 'ArrowUp'), at('clip', 'ArrowDown')]).toEqual([true, true]);
  });
});
