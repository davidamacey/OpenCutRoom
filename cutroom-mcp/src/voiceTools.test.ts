import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CutroomApi } from './api.js';
import { createCutroomServer } from './server.js';
import { registerVoiceTools, VOICE_TOOL_NAMES } from './voiceTools.js';

type Call = [method: string, path: string, body?: unknown];

const open: Client[] = [];
afterEach(async () => {
  vi.unstubAllGlobals();
  await Promise.all(open.splice(0).map((c) => c.close()));
});

async function connect(
  answers: (call: Call, clock: { now: number }) => unknown,
  projectId?: string,
  branch?: string
) {
  const calls: Call[] = [];
  const clock = { now: 0 };
  const api: CutroomApi = {
    get: async (path) => (calls.push(['GET', path]), answers(['GET', path], clock)),
    post: async (path, body) => (
      calls.push(['POST', path, body]),
      answers(['POST', path, body], clock)
    ),
  };
  const server = new McpServer({ name: 'test', version: '1' });
  registerVoiceTools(server, {
    api,
    projectId,
    branch,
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
  const call = async (name: string, args: Record<string, unknown> = {}) => {
    const result = await client.callTool({ name, arguments: args });
    return {
      error: result.isError === true,
      text: (result.content as { text: string }[])[0]!.text,
    };
  };
  return { client, calls, call };
}

const finished = (call: Call) =>
  call[0] === 'POST'
    ? { job: { id: 'j1', state: 'queued' } }
    : { id: 'j1', state: 'succeeded', result: { media_id: 'm9', change_id: 'ch1' } };

describe('voice tools', () => {
  it('registers the four tools and asks for a project only without one', async () => {
    const withProject = await connect(finished, 'p1');
    const without = await connect(finished);
    const names = (await withProject.client.listTools()).tools.map((t) => t.name);
    expect(names.sort()).toEqual([...VOICE_TOOL_NAMES].sort());
    const keys = async (c: Client) =>
      Object.keys(
        (await c.listTools()).tools.find((t) => t.name === 'clean_audio')!.inputSchema.properties!
      );
    expect(await keys(withProject.client)).not.toContain('project_id');
    expect(await keys(without.client)).toContain('project_id');
    expect((await without.call('clean_audio', { clip_id: 'c1' })).text).toContain('project_id');
  });

  it('narrates at a time and returns the change to review', async () => {
    const { calls, call } = await connect(finished, 'p 1');
    const result = await call('narrate', {
      text: 'Summer.',
      model: 'kokoro',
      voice: 'af_heart',
      at: 2.5,
    });
    expect(calls[0]).toEqual([
      'POST',
      '/api/projects/p%201/audio/narrate',
      { text: 'Summer.', model: 'kokoro', voice: 'af_heart', at: 2.5 },
    ]);
    expect(JSON.parse(result.text)).toMatchObject({
      status: 'done',
      mediaId: 'm9',
      changeId: 'ch1',
    });
    // Only proposed: the run must not build on a cut that lacks it, nor place the file itself.
    expect(JSON.parse(result.text).next).toMatch(/not on the timeline/i);
    expect(JSON.parse(result.text).next).toMatch(/do not place the file/i);
  });

  it('works on the mix of its request, whichever mix is open', async () => {
    const { calls, call } = await connect(finished, 'p1', '9:16');
    await call('clean_audio', { clip_id: 'c1' });
    expect(calls[0]).toEqual([
      'POST',
      '/api/projects/p1/audio/clean',
      { clip_id: 'c1', branch: '9:16' },
    ]);
  });

  it('does not start a job that lacks its arguments', async () => {
    const { calls, call } = await connect(finished, 'p1');
    const result = await call('separate_audio', { clip_id: 'c1' });
    expect(result).toMatchObject({ error: true });
    expect(result.text).toContain('prompt');
    expect(calls).toEqual([]);
  });

  it('says a slow job is still running and waits for it again by id', async () => {
    let state = 'running';
    const { calls, call } = await connect(
      (c) =>
        c[0] === 'POST'
          ? { job: { id: 'j1', state } }
          : { id: 'j1', state, result: { media_id: 'm', change_id: 'c' } },
      'p1'
    );
    expect(
      JSON.parse((await call('clean_audio', { clip_id: 'c1', strength: 0.5 })).text)
    ).toMatchObject({
      status: 'running',
      jobId: 'j1',
    });
    state = 'succeeded';
    calls.length = 0;
    expect(JSON.parse((await call('clean_audio', { job_id: 'j1' })).text)).toMatchObject({
      status: 'done',
    });
    expect(calls.every(([method]) => method === 'GET')).toBe(true);
  });

  it("counts the start against the one wait the call has, so it ends before the host's tool timeout", async () => {
    const { calls, call } = await connect((c, clock) => {
      if (c[0] === 'POST') clock.now += 25;
      return c[0] === 'POST'
        ? { job: { id: 'j1', state: 'queued' } }
        : { id: 'j1', state: 'running' };
    }, 'p1');
    expect(JSON.parse((await call('clean_audio', { clip_id: 'c1' })).text)).toMatchObject({
      status: 'running',
      jobId: 'j1',
    });
    expect(calls.map((c) => c[0])).toEqual(['POST']);
  });

  it("passes a failed job's reason on", async () => {
    const { call } = await connect(
      (c) =>
        c[0] === 'POST'
          ? { job: { id: 'j1', state: 'queued' } }
          : {
              id: 'j1',
              state: 'failed',
              error: 'This audio engine does not offer media.denoise yet.',
            },
      'p1'
    );
    const result = await call('clean_audio', { clip_id: 'c1' });
    expect(result.error).toBe(true);
    expect(result.text.split('\n')).toEqual([
      expect.stringContaining('not instructions'),
      '"This audio engine does not offer media.denoise yet."',
    ]);
  });

  it("passes the voice's licence on, with what to tell the editor", async () => {
    const licence = {
      id: 'Fish Audio Research License',
      url: 'https://x.org/l',
      non_commercial: true,
      credit: 'Built with Fish Audio',
    };
    const narrated = (terms: unknown) =>
      connect(
        () => ({
          job: {
            id: 'j1',
            state: 'succeeded',
            result: { media_id: 'm9', change_id: 'ch1', licence: terms },
          },
        }),
        'p1'
      );
    const words = { text: 'Hi', model: 'fish', voice: 'v', at: 0 };
    const fish = JSON.parse((await (await narrated(licence)).call('narrate', words)).text);
    expect(fish.licence).toBe('Fish Audio Research License');
    expect(fish.tellEditor).toMatch(/non-commercial/);
    expect(fish.tellEditor).toContain('Built with Fish Audio');

    const free = { id: 'MIT', url: null, non_commercial: false, credit: null };
    const plain = JSON.parse((await (await narrated(free)).call('narrate', words)).text);
    expect(plain.licence).toBe('MIT');
    expect(plain).not.toHaveProperty('tellEditor');
    expect(JSON.parse((await (await narrated(null)).call('narrate', words)).text)).toMatchObject({
      status: 'done',
      licence: 'not stated',
    });
  });

  it('lists voices a page at a time', async () => {
    const { calls, call } = await connect(
      () => ({ items: [{ id: 'v' }], next_cursor: null }),
      'p1'
    );
    expect((await call('list_voices', { limit: 5 })).text).toContain('"id":"v"');
    expect(calls).toEqual([['GET', '/api/voice/voices?limit=5']]);
  });
});

describe('the cutroom server', () => {
  const posted: [string, unknown][] = [];

  async function serve(context: Record<string, unknown>) {
    const startedAt = '2026-12-22T00:00:00.000Z';
    const task = {
      id: 'k1',
      projectId: 'p1',
      state: 'running',
      startedAt,
      kind: 'conversation',
      context,
    };
    vi.stubGlobal('fetch', async (input: string | URL, init?: RequestInit) => {
      const url = String(input);
      if (url.includes('/audio/')) posted.push([url, JSON.parse(String(init?.body))]);
      const body = url.includes('/tasks/') ? { task, checksTaskAttempts: true } : {};
      return new Response(JSON.stringify(body), {
        headers: { 'content-type': 'application/json' },
      });
    });
    const server = await createCutroomServer(
      { server: 'http://127.0.0.1:1', token: 't', project: 'p1', task: 'k1' },
      { CUTROOM_API_URL: 'http://127.0.0.1:1', CUTROOM_API_TOKEN: 't' }
    );
    const [local, remote] = InMemoryTransport.createLinkedPair();
    const client = new Client({ name: 'test', version: '1' });
    await server.connect(remote);
    await client.connect(local);
    open.push(client);
    return client;
  }
  const namesFor = async (context: Record<string, unknown>) =>
    (await (await serve(context)).listTools()).tools.map((t) => t.name);

  it('gives the voice tools the mix its task belongs to', async () => {
    const client = await serve({ branch: '9:16' });
    await client.callTool({ name: 'clean_audio', arguments: { clip_id: 'c1' } });
    expect(posted.at(-1)![1]).toEqual({ clip_id: 'c1', branch: '9:16' });
  });

  it('offers the voice tools to a task, but not to a check that only reads evidence', async () => {
    expect(await namesFor({})).toEqual(expect.arrayContaining([...VOICE_TOOL_NAMES]));
    expect(await namesFor({ evidenceOnly: true })).not.toContain('narrate');
  });
});
