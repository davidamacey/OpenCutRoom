import { describe, expect, it } from 'vitest';
import { Paged } from './paged.svelte.js';
import type { Page } from './types.js';

const page = (items: string[], next_cursor: string | null): Page<string> => ({
  items,
  next_cursor,
});

describe('Paged', () => {
  it('passes the cursor on until there is none', async () => {
    const asked: (string | null)[] = [];
    const list = new Paged<string>();
    await list.load(async (cursor) => {
      asked.push(cursor);
      return cursor ? page(['b'], null) : page(['a'], 'c1');
    });
    await list.more();
    await list.more();
    expect(list.items).toEqual(['a', 'b']);
    expect(asked).toEqual([null, 'c1']);
  });

  it('ignores the answer to a list that was replaced', async () => {
    const list = new Paged<string>();
    let answer: (value: Page<string>) => void = () => {};
    const slow = list.load(() => new Promise((resolve) => (answer = resolve)));
    await list.load(async () => page(['new'], null));
    answer(page(['old'], 'x'));
    await slow;
    expect(list.items).toEqual(['new']);
    expect(list.cursor).toBeNull();
    expect(list.loading).toBe(false);
  });
});
