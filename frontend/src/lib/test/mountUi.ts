/** Mount a component for a test and unmount every one in `afterEach`. From Cropwright. */
import { afterEach } from 'vitest';
import { createRawSnippet, flushSync, mount, unmount, type Component } from 'svelte';

const live: { instance: ReturnType<typeof mount>; target: HTMLElement }[] = [];

afterEach(() => {
  while (live.length) {
    const { instance, target } = live.pop()!;
    void unmount(instance);
    target.remove();
  }
});

/** A snippet prop that renders `markup`, which must be one element. */
export function snip(markup: string) {
  return createRawSnippet(() => ({ render: () => markup }));
}

export function mountUi(
  component: Component<never>,
  props: Record<string, unknown> = {}
): HTMLElement {
  const target = document.createElement('div');
  document.body.appendChild(target);
  const instance = mount(component, { target, props: props as never });
  live.push({ instance, target });
  flushSync();
  return target;
}
