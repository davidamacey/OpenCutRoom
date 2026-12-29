/**
 * Puts spoken words in a text box where the cursor is, in place of what is selected, with a space on either side where
 * one is missing. The box's own `input` event tells whatever is bound to it. False when the box's `maxlength` cut them.
 */
export function insertWords(box: HTMLTextAreaElement, words: string): boolean {
  const { selectionStart, selectionEnd, value, maxLength } = box;
  const before = value.slice(0, selectionStart);
  const after = value.slice(selectionEnd);
  const text = `${/\S$/.test(before) ? ' ' : ''}${words}${/^[^\s.,;:!?)]/.test(after) ? ' ' : ''}`;
  // A script may write past `maxlength`, which only holds typing back.
  const room = maxLength < 0 ? text.length : Math.max(0, maxLength - before.length - after.length);
  box.setRangeText(text.slice(0, room), selectionStart, selectionEnd, 'end');
  box.dispatchEvent(new Event('input', { bubbles: true }));
  return text.length <= room;
}
