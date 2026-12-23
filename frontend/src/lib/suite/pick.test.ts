import { describe, expect, it } from 'vitest';
import {
  openPullRequest,
  parseOpenLink,
  parseEditorLink,
  projectAddress,
  pullRequest,
} from './pick.js';
import type { Item } from './types.js';

function item(image_id: string, more: Partial<Item> = {}): Item {
  return {
    image_id,
    kind: 'video',
    taken_local: null,
    duration_s: 60,
    alt: null,
    moment: null,
    ...more,
  };
}

const moment = { t_s: 41, start_s: 40, end_s: 42, time_words: '0:41', why_words: null };

describe('pullRequest', () => {
  it('only copies items picked from an album', () => {
    expect(pullRequest('family', [item('a'), item('b')])).toEqual({
      op_project: 'family',
      item_ids: ['a', 'b'],
    });
  });

  it('sends spans for the timeline once a moment is picked', () => {
    const picks = [
      item('a', { moment }),
      item('b'),
      item('c', { kind: 'photo', duration_s: null }),
    ];
    expect(pullRequest('family', picks).moments).toEqual([
      { image_id: 'a', start_s: 40, end_s: 42 },
      { image_id: 'b', start_s: 0, end_s: 60 },
      { image_id: 'c', start_s: 0, end_s: 3 },
    ]);
  });
});

describe('the /open link', () => {
  const parse = (text: string) => parseOpenLink(new URLSearchParams(text));

  it('reads the item and its times', () => {
    expect(parse('asset=ab12&t=4.5&end=9&library=family')).toEqual({
      asset: 'ab12',
      library: 'family',
      t: 4.5,
      end: 9,
    });
  });

  it('refuses a link without a usable item and drops bad times', () => {
    expect(parse('t=4')).toBeNull();
    expect(parse('asset=..%2Fx')).toBeNull();
    expect(parse('asset=ab&t=-1&end=x')).toMatchObject({ t: null, end: null });
    expect(parse('asset=ab&t=9&end=3')).toMatchObject({ t: 9, end: null });
  });

  it('places the named span, or ten seconds from the start', () => {
    expect(openPullRequest('family', parse('asset=ab&t=5')!).moments).toEqual([
      { image_id: 'ab', start_s: 5, end_s: 15 },
    ]);
    expect(openPullRequest('family', parse('asset=ab')!)).toEqual({
      op_project: 'family',
      item_ids: ['ab'],
    });
  });

  it('opens an existing project at the moment', () => {
    expect(projectAddress('p1', 'm1', parse('asset=ab&t=5')!)).toBe('/p/p1?media=m1&t=5');
  });

  it('reads back in the editor what the address put there', () => {
    const address = projectAddress('p1', 'm1', parse('asset=ab&t=5&end=9')!);
    const params = new URL(address, 'http://x').searchParams;
    expect(parseEditorLink(params)).toEqual({ media: 'm1', t: 5, end: 9 });
    expect(parseEditorLink(new URLSearchParams('media=m1&t=-1&end=2'))).toEqual({
      media: 'm1',
      t: 0,
      end: 2,
    });
    expect(parseEditorLink(new URLSearchParams('media=../x'))).toBeNull();
    expect(parseEditorLink(new URLSearchParams('t=4'))).toBeNull();
  });
});
