/** Every tool of ours that answers with library or service data, given more than fits. */
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createCutroomServer } from './server.js';

const STARTED = '2026-12-22T00:00:00.000Z';
const closing: (() => Promise<unknown>)[] = [];
afterEach(async () => {
  vi.unstubAllGlobals();
  await Promise.all(closing.splice(0).map((close) => close()));
});

const long = (count: number) =>
  Array.from({ length: count }, (_, i) => ({
    image_id: `i${i}`,
    name: `n${i}`,
    caption: 'c'.repeat(400),
  }));

/** The engine and cutroom's API in one stub. A paged list answers `limit` items and a cursor that says so. */
function answers(agent: string, asked: string[]) {
  vi.stubGlobal('fetch', async (input: string | URL) => {
    const url = new URL(String(input));
    const json = (body: unknown) =>
      new Response(JSON.stringify(body), { headers: { 'content-type': 'application/json' } });
    if (url.pathname.includes('/tasks/')) {
      const task = {
        id: 'k1',
        projectId: 'p1',
        state: 'running',
        startedAt: STARTED,
        kind: 'conversation',
        instruction: 'cut',
        context: {},
        agent,
      };
      return json({ task, checksTaskAttempts: true });
    }
    if (url.host !== 'cutroom.test') return json({});
    asked.push(url.pathname + url.search);
    const limit = Number(url.searchParams.get('limit') ?? 200);
    if (url.pathname.endsWith('/cues')) {
      const items = Array.from({ length: 2_000 }, (_, i) => ({
        kind: 'event',
        code: 'laughter',
        start: i,
        end: i + 1,
        origin: 'm',
      }));
      return json({ state: 'ready', items, slots: [], emotion: 'off', truncated: false });
    }
    if (url.pathname.endsWith('/sound-facts')) {
      return json({
        files: ['m1: -18 LUFS'],
        items: long(limit),
        next_cursor: `after-${limit}`,
        job: null,
      });
    }
    return json({ items: long(limit), next_cursor: `after-${limit}` });
  });
}

async function connect(agent: string) {
  const asked: string[] = [];
  answers(agent, asked);
  const env = { CUTROOM_API_URL: 'http://cutroom.test', CUTROOM_API_TOKEN: 't' };
  const options = { server: 'http://127.0.0.1:1', token: 't', project: 'p1', task: 'k1', agent };
  const server = await createCutroomServer(options, env);
  const [local, remote] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'test', version: '1' });
  await server.connect(remote);
  await client.connect(local);
  closing.push(() => client.close());
  const call = async (name: string, args: Record<string, unknown>) => {
    const result = await client.callTool({ name, arguments: args });
    const text = (result.content as { text: string }[])[0]!.text;
    return { text, body: JSON.parse(text.slice(text.indexOf('\n') + 1)) };
  };
  return { asked, call };
}

// The character limits are Scarlet's per harness: 9,000 for Gemini, 40,000 under Claude Code's 50,000.
describe.each([
  ['gemini', 9_000],
  ['claude', 40_000],
])('results for %s', (agent, limit) => {
  it.each([
    ['find_moments', { q: 'cake', limit: 200 }],
    ['media_facts', { limit: 200 }],
    ['shot_candidates', { limit: 200 }],
    ['list_voices', { limit: 200 }],
    ['list_music', { limit: 200 }],
    ['sound_facts', { limit: 200 }],
    ['list_creative_models', {}],
  ])('%s fits, parses and keeps a cursor that matches what it shows', async (name, args) => {
    const { call } = await connect(agent);
    const { text, body } = await call(name, args);
    expect(text.length).toBeLessThanOrEqual(limit);
    expect(Object.keys(body)[0]).toBe('next_cursor');
    expect(body.items.length).toBeGreaterThan(0);
    // A list that was asked again with a smaller limit loses nothing between this page and the next.
    if (name !== 'list_creative_models')
      expect(body.next_cursor).toBe(`after-${body.items.length}`);
  });

  // Not in the list above: a library counts pages, and few searches a day are free, so it is not asked a second time.
  it('search_sounds fits and asks the library once', async () => {
    const { asked, call } = await connect(agent);
    const { text, body } = await call('search_sounds', { query: 'rain', limit: 50 });
    expect(text.length).toBeLessThanOrEqual(limit);
    expect(body.items.length).toBeGreaterThan(0);
    expect(asked).toEqual(['/api/sounds/search?q=rain&sound=music&source=openverse&limit=50']);
  });

  it('cues_get fits and parses', async () => {
    const { call } = await connect(agent);
    const { text, body } = await call('cues_get', { media_id: 'm1' });
    expect(text.length).toBeLessThanOrEqual(limit);
    expect(body.omitted).toBeGreaterThan(0);
    expect(body.cues[0]).toMatchObject({ code: 'laughter', start: 0 });
  });
});
