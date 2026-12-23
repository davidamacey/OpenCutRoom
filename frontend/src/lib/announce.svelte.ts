/** Text for screen readers. `Announcer` renders it; a repeated message still counts as new. */
import { untrack } from 'svelte';

/** `said` counts the messages, so a live region can tell a new one from one said before it was on the page. */
export const announcer = $state({ text: '', said: 0 });

export function announce(text: string): void {
  untrack(() => {
    announcer.text = announcer.text === text ? `${text}\u00a0` : text;
    announcer.said += 1;
  });
}

/** For when the control that had focus is removed from the page. */
export function focusMain(): void {
  document.getElementById('main')?.focus();
}
