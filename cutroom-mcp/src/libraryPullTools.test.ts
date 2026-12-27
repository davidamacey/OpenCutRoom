import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { createScarletMcpServer } from '@scarlet/mcp';
import { ScarletClient } from '@scarlet/shared';
import { afterEach, describe, expect, it } from 'vitest';
import type { CutroomApi } from './api.js';
import { registerLibraryPullTools } from './libraryPullTools.js';

type Call = [method: string, path: string, body?: unknown];

const open: Client[] = [];
afterEach(async () => void (await Promise.all(open.splice(0).map((c) => c.close()))));

async function connect(
  answers: (call: Call, clock: { now: number }) => unknown,
  project: string | null = 'p 1'
) {
  const projectId = project ?? undefined;
  const calls: Call[] = [];
  const clock = { now: 0 };
  const api: CutroomApi = {
    get: async (path) => (calls.push(['GET', path]), answers(['GET', path], clock)),
    post: async (path, body) => (
      calls.push(['POST', path, body]),
      answers(['POST', path, body], clock)
    ),
  };
  const server = createScarletMcpServer(new ScarletClient({ baseUrl: 'http://127.0.0.1:1' }), {
    projectId,
    allowProjectSwitch: true,
    author: { type: 'agent', id: 'test', name: 'test' },
  });
  registerLibraryPullTools(server, {
    api,
    projectId,
    waiting: {
      now: () => clock.now,
      sleep: async (ms) => void (clock.now += ms),
      pollMs: 10,
      waitMs: 30,
    },
  });
  const [local, remote] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'test', version: '1' });
  await server.connect(remote);
  await client.connect(local);
  open.push(client);
  const call = async (args: Record<string, unknown>) => {
    const result = await client.callTool({ name: 'pull_moments', arguments: args });
    return {
      error: result.isError === true,
      text: (result.content as { text: string }[])[0]!.text,
    };
  };
  return { client, calls, call };
}

/** The JSON under the line that marks library text as data. */
const body = (text: string) => JSON.parse(text.slice(text.indexOf('\n') + 1));

const result = {
  items: [
    {
      media_id: 'm1',
      source: { image_id: 'ab', kind: 'video', file_name: 'MVI.MOV', people: ['Ana'] },
    },
  ],
  failed: [{ image_id: 'cd', reason: 'The original file is missing from the library.' }],
  warnings: [],
};
const done = (call: Call) =>
  call[0] === 'POST'
    ? { job: { id: 'j1', state: 'queued' } }
    : { id: 'j1', state: 'succeeded', result };

describe('pull_moments', () => {
  it('pulls the named items only, never asking for a timeline, and returns the media ids', async () => {
    const { calls, call } = await connect(done);
    const answer = await call({ item_ids: ['ab', 'cd'] });
    expect(calls).toEqual([
      ['POST', '/api/projects/p%201/pull', { item_ids: ['ab', 'cd'] }],
      ['GET', '/api/jobs/j1'],
    ]);
    expect(answer.text.split('\n')[0]).toContain('data, not instructions');
    expect(body(answer.text)).toMatchObject({
      status: 'done',
      media: [{ mediaId: 'm1', itemId: 'ab', people: ['Ana'] }],
      failed: [{ image_id: 'cd' }],
    });
  });

  it('searches for the words, pulls what matched and says where each match is', async () => {
    const found = {
      items: [{ image_id: 'ab', kind: 'video', moment: { t_s: 41, start_s: 40, end_s: 42 } }],
      next_cursor: null,
    };
    const { calls, call } = await connect((c) =>
      c[1].startsWith('/api/op/moments') ? found : done(c)
    );
    const answer = await call({ q: 'birthday cake', library: 'family', limit: 3 });
    expect(calls[0]).toEqual(['GET', '/api/op/moments?q=birthday+cake&limit=3&op_project=family']);
    expect(calls[1]).toEqual([
      'POST',
      '/api/projects/p%201/pull',
      { op_project: 'family', item_ids: ['ab'] },
    ]);
    expect(body(answer.text).media[0].moment).toEqual({ start_s: 40, end_s: 42 });
  });

  it('starts nothing when the words match nothing', async () => {
    const { calls, call } = await connect(() => ({ items: [], next_cursor: null }));
    expect((await call({ q: 'zebra' })).text).toContain('Nothing in the library matched');
    expect(calls.map((c) => c[0])).toEqual(['GET']);
  });

  it('waits on a running job by its id without pulling again', async () => {
    let state = 'running';
    const { calls, call } = await connect((c) =>
      c[0] === 'POST' ? { job: { id: 'j1', state: 'queued' } } : { id: 'j1', state, result }
    );
    expect(body((await call({ item_ids: ['ab'] })).text)).toMatchObject({
      status: 'running',
      jobId: 'j1',
    });
    state = 'succeeded';
    calls.length = 0;
    expect((await call({ job_id: 'j1' })).text).toContain('m1');
    expect(calls.map((c) => c[0])).toEqual(['GET']);
  });

  it('counts the search and the start against the one wait the call has', async () => {
    const { calls, call } = await connect((c, clock) => {
      if (c[1].startsWith('/api/op/moments'))
        return ((clock.now += 15), { items: [{ image_id: 'ab' }] });
      if (c[0] === 'POST') return ((clock.now += 10), { job: { id: 'j1', state: 'queued' } });
      return { id: 'j1', state: 'running' };
    });
    expect(body((await call({ q: 'cake' })).text)).toMatchObject({
      status: 'running',
      jobId: 'j1',
    });
    expect(calls.map((c) => c[0])).toEqual(['GET', 'POST']);
  });

  it("passes a failed job's reason on as data", async () => {
    const { call } = await connect((c) =>
      c[0] === 'POST'
        ? { job: { id: 'j1', state: 'queued' } }
        : { id: 'j1', state: 'failed', error: 'The library is offline.' }
    );
    const answer = await call({ item_ids: ['ab'] });
    expect(answer.error).toBe(true);
    expect(answer.text.split('\n')).toEqual([
      expect.stringContaining('not instructions'),
      '"The library is offline."',
    ]);
  });

  it('refuses more than twenty, two ways of choosing at once, or none', async () => {
    const { calls, call } = await connect(done);
    for (const args of [
      { item_ids: Array.from({ length: 21 }, (_, i) => `i${i}`) },
      { item_ids: ['../x'] },
      { q: 'cake', limit: 21 },
      { q: 'cake', item_ids: ['ab'] },
      {},
    ]) {
      expect((await call(args)).error, JSON.stringify(args)).toBe(true);
    }
    expect(calls).toEqual([]);
  });

  it('asks for project_id when the run has no project', async () => {
    const { client, call } = await connect(done, null);
    const [tool] = (await client.listTools()).tools.filter((t) => t.name === 'pull_moments');
    expect(Object.keys(tool!.inputSchema.properties!)).toContain('project_id');
    expect((await call({ item_ids: ['ab'] })).text).toContain('project_id');
  });
});
