// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { insertWords } from './insertWords';

function box(value: string, from = value.length, to = from) {
  const el = document.createElement('textarea');
  el.value = value;
  el.setSelectionRange(from, to);
  return el;
}

describe('insertWords', () => {
  it.each([
    ['an empty box', '', 0, 0, 'cut the ums'],
    ['after a word', 'Please', 6, 6, 'Please cut the ums'],
    ['after a space', 'Please ', 7, 7, 'Please cut the ums'],
    ['between words', 'Please now', 6, 6, 'Please cut the ums now'],
    ['before a full stop', 'Please.', 6, 6, 'Please cut the ums.'],
    ['over a selection', 'Please wait now', 7, 11, 'Please cut the ums now'],
  ])('puts them in %s', (_, value, from, to, expected) => {
    const el = box(value, from, to);
    expect(insertWords(el, 'cut the ums')).toBe(true);
    expect(el.value).toBe(expected);
  });

  it('tells what is bound to the box, and leaves the cursor after the words', () => {
    const el = box('Please now', 6);
    let heard = '';
    el.addEventListener('input', () => (heard = el.value));
    insertWords(el, 'wait');
    expect(heard).toBe('Please wait now');
    expect(el.value.slice(0, el.selectionStart)).toBe('Please wait');
  });

  it('keeps to the length of the box and says so', () => {
    const el = box('abc');
    el.maxLength = 8;
    expect(insertWords(el, 'defghi')).toBe(false);
    expect(el.value).toBe('abc defg');
  });
});
