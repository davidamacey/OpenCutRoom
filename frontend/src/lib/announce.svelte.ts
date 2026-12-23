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
