// Counts how often an effect that reads `read` runs, as a component drawing it would: a test of what a change wakes.
// https://svelte.dev/docs/svelte/$effect#$effect.root
import { flushSync } from 'svelte';

export function watch(read: () => unknown): { runs: () => number; stop: () => void } {
  let runs = 0;
  const stop = $effect.root(() => {
    $effect(() => {
      read();
      runs++;
    });
  });
  flushSync();
  return {
    runs: () => {
      flushSync();
      return runs;
    },
    stop,
  };
}

/** Props a test can change after mounting: a deep state object. */
export function reactive<T extends object>(value: T): T {
  const state = $state(value);
  return state;
}
