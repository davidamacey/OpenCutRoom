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

/** An engine that answers the two reads made before the server is built. */
function engine(task: Record<string, unknown>) {
  vi.stubGlobal('fetch', async (input: string | URL) => {
    const body = String(input).includes('/tasks/') ? { task, checksTaskAttempts: true } : {};
    return new Response(JSON.stringify(body), { headers: { 'content-type': 'application/json' } });
  });
}

const options = { server: 'http://127.0.0.1:1', token: 't', project: 'p1', task: 'k1' };
const task = (context: Record<string, unknown> = {}) => ({
  id: 'k1',
  projectId: 'p1',
  state: 'running',
  startedAt: STARTED,
  kind: 'conversation',
  instruction: 'cut it',
  context,
});

async function toolNames(server: Awaited<ReturnType<typeof createCutroomServer>>) {
  const [local, remote] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'test', version: '1' });
  await server.connect(remote);
  await client.connect(local);
  closing.push(() => client.close());
  return (await client.listTools()).tools.map((t) => t.name);
}

describe('createCutroomServer', () => {
  it("builds the task's server with Scarlet's tools and ours", async () => {
    engine(task());
    const names = await toolNames(await createCutroomServer(options, {}));
    expect(names).toEqual(
      expect.arrayContaining([
        'timeline_get',
        'generate_video',
        'find_moments',
        'pull_moments',
        'clean_audio',
        'add_music',
        'generate_music',
        'generate_sound_effect',
        'search_sounds',
        'add_sound',
        'reel_check',
      ])
    );
  });

  it('gives a check that only reads evidence none of our tools', async () => {
    engine(task({ evidenceOnly: true }));
    const names = await toolNames(await createCutroomServer(options, {}));
    expect(names).not.toContain('generate_video');
    expect(names).not.toContain('generate_music');
    expect(names).not.toContain('search_sounds');
    expect(names).not.toContain('pull_moments');
    expect(names).not.toContain('add_music');
  });

  it("checks the reel of the run's own mix, also for a check that only reads", async () => {
    const asked: string[] = [];
    vi.stubGlobal('fetch', async (input: string | URL) => {
      const url = String(input);
      const running = task({ evidenceOnly: true, branch: 'Teaser' });
      let body: unknown = url.includes('/tasks/')
        ? { task: running, checksTaskAttempts: true }
        : {};
      if (url.startsWith('http://cutroom.test')) {
        asked.push(url);
        body = { duration_s: 0, checks: [], beat_offsets: [] };
      }
      return new Response(JSON.stringify(body), {
        headers: { 'content-type': 'application/json' },
      });
    });
    const env = { CUTROOM_API_URL: 'http://cutroom.test', CUTROOM_API_TOKEN: 't' };
    const server = await createCutroomServer(options, env);
    const [local, remote] = InMemoryTransport.createLinkedPair();
    const client = new Client({ name: 'test', version: '1' });
    await server.connect(remote);
    await client.connect(local);
    closing.push(() => client.close());
    const result = await client.callTool({ name: 'reel_check', arguments: {} });
    expect(result.isError).not.toBe(true);
    expect(asked).toEqual(['http://cutroom.test/api/projects/p1/reel-check?mix=Teaser']);
  });

  it('refuses a task attempt that has been replaced', async () => {
    engine(task());
    await expect(
      createCutroomServer(options, { SCARLET_TASK_STARTED_AT: '2026-01-01T00:00:00.000Z' })
    ).rejects.toThrow('no longer active');
  });

  it('refuses to start without an engine address', async () => {
    await expect(createCutroomServer({}, {})).rejects.toThrow('missing --server');
  });
});
