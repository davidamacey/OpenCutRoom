// @vitest-environment jsdom
import { flushSync } from 'svelte';
import { expect, it } from 'vitest';
import { mountUi, snip } from '#lib/test/mountUi.js';
import Group from './Group.svelte';

it('stays open when its title changes', () => {
  const props = $state({ title: 'Colour grade', children: snip('<p>inside</p>') });
  const details = mountUi(Group as never, props).querySelector('details')!;
  details.open = true;
  details.dispatchEvent(new Event('toggle'));
  flushSync();
  props.title = 'Colour grade (1)';
  flushSync();
  expect(details.open).toBe(true);
});
