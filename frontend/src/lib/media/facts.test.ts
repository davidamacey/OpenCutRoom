// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MediaFacts } from './facts.svelte.js';

afterEach(() => vi.unstubAllGlobals());

const item = (id: string, rating = 0) => ({
  media_id: id,
  name: id,
  kind: 'video',
  rating,
  keywords: [],
  people: [],
  objects: [],
  favourite: false,
  analysis: { source: 'none' },
});

function serve(answers: Record<string, unknown>) {
  const sent: { method: string; path: string; body: unknown }[] = [];
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init: RequestInit) => {
      const address = new URL(url, 'http://localhost');
      const path = `${address.pathname}${address.search}`;
      sent.push({
        method: init.method ?? 'GET',
        path,
        body: init.body ? JSON.parse(String(init.body)) : undefined,
      });
      return new Response(JSON.stringify(answers[path]), { status: path in answers ? 200 : 502 });
    })
  );
  return sent;
}

describe('MediaFacts', () => {
  it('reads every page', async () => {
    serve({
      '/api/projects/p/media-facts': { items: [item('a')], next_cursor: 'two' },
      '/api/projects/p/media-facts?cursor=two': { items: [item('b', 4)], next_cursor: null },
    });
    const facts = new MediaFacts('p');
    await facts.load();
    expect([...facts.byId.keys()]).toEqual(['a', 'b']);
    expect(facts.byId.get('b')!.rating).toBe(4);
  });

  it('puts rating and keywords and keeps what the server answers', async () => {
    const sent = serve({
      '/api/projects/p/media-facts': { items: [item('a')] },
      '/api/projects/p/media/a/marks': { rating: 3, keywords: ['sea'] },
    });
    const facts = new MediaFacts('p');
    await facts.load();
    await facts.mark('a', { rating: 3, keywords: [' sea ', ''] });
    expect(sent.at(-1)).toEqual({
      method: 'PUT',
      path: '/api/projects/p/media/a/marks',
      body: { rating: 3, keywords: ['sea'] },
    });
    expect(facts.byId.get('a')).toMatchObject({ rating: 3, keywords: ['sea'] });
  });

  it('says why the facts could not be read', async () => {
    serve({});
    const facts = new MediaFacts('p');
    await facts.load();
    expect(facts.error).toBe('The server answered 502.');
  });
});
