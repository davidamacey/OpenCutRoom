import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { afterEach, describe, expect, it } from 'vitest';
import { registerMusicFitTools } from './musicFitTools.js';

type Call = [method: string, path: string, body?: unknown];

const open: Client[] = [];
afterEach(async () => void (await Promise.all(open.splice(0).map((c) => c.close()))));

async function connect(job: Record<string, unknown>) {
  const calls: Call[] = [];
  const clock = { now: 0 };
  const server = new McpServer({ name: 'test', version: '1' });
  registerMusicFitTools(server, {
    api: {
      get: async (path) => (calls.push(['GET', path]), { id: 'j1', ...job }),
      post: async (path, body) => (
        calls.push(['POST', path, body]),
        { job: { id: 'j1', state: 'queued' } }
      ),
    },
    projectId: 'p1',
    branch: 'Teaser',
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
    const result = await client.callTool({ name: 'fit_music', arguments: args });
    return {
      error: result.isError === true,
      text: (result.content as { text: string }[])[0]!.text,
    };
  };
  return { calls, call };
}

const result = { media_id: 'mu', change_id: 'ch1', length_s: 30.5, target_s: 30, joins_s: [8.5] };

describe('fit_music', () => {
  it("fits the song on the run's mix and says the change waits for review", async () => {
    const { calls, call } = await connect({ state: 'succeeded', result });
    const answer = await call({ clip_id: 's1', target_s: 30 });
    expect(calls[0]).toEqual([
      'POST',
      '/api/projects/p1/audio/fit',
      { clip_id: 's1', target_s: 30, branch: 'Teaser' },
    ]);
    expect(JSON.stringify(calls)).not.toContain('autoApprove');
    expect(JSON.parse(answer.text)).toMatchObject({
      status: 'done',
      changeId: 'ch1',
      length_s: 30.5,
      joins_s: [8.5],
    });
    expect(answer.text).toContain('review');
  });

  it('passes on why a song cannot be fitted', async () => {
    const { call } = await connect({ state: 'failed', error: 'The song is too short.' });
    expect(await call({ media_id: 'mu' })).toEqual({
      error: true,
      text: expect.stringContaining('too short'),
    });
  });

  it('waits again on a job it is given', async () => {
    const { calls, call } = await connect({ state: 'running' });
    expect(JSON.parse((await call({ job_id: 'j1' })).text)).toMatchObject({
      status: 'running',
      jobId: 'j1',
    });
    expect(calls.every(([method]) => method === 'GET')).toBe(true);
  });
});
