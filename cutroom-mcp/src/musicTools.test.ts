import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { afterEach, describe, expect, it } from 'vitest';
import type { CutroomApi } from './api.js';
import { MUSIC_TOOL_NAMES, registerMusicTools } from './musicTools.js';

type Call = [method: string, path: string, body?: unknown];

const open: Client[] = [];
afterEach(async () => void (await Promise.all(open.splice(0).map((c) => c.close()))));

async function connect(answers: (call: Call) => unknown, project: string | null = 'p 1') {
  const projectId = project ?? undefined;
  const calls: Call[] = [];
  const clock = { now: 0 };
  const api: CutroomApi = {
    get: async (path) => (calls.push(['GET', path]), answers(['GET', path])),
    post: async (path, body) => (calls.push(['POST', path, body]), answers(['POST', path, body])),
  };
  const server = new McpServer({ name: 'test', version: '1' });
  registerMusicTools(server, {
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
  const call = async (name: string, args: Record<string, unknown>) => {
    const result = await client.callTool({ name, arguments: args });
    return {
      error: result.isError === true,
      text: (result.content as { text: string }[])[0]!.text,
    };
  };
  return { client, calls, call };
}

/** The JSON under the line that marks library text as data. */
const body = (text: string) => JSON.parse(text.slice(text.indexOf('\n') + 1));

const track = {
  track_id: 't1',
  title: 'Dawn',
  artist: 'A',
  licence: 'cc_by',
  bpm: 96,
  credit: 'Music: Dawn by A, CC BY',
};
const added = { media_id: 'm9', ...track };
const done = (call: Call) =>
  call[0] === 'POST'
    ? { job: { id: 'j1', state: 'queued' } }
    : { id: 'j1', state: 'succeeded', result: added };

describe('music tools', () => {
  it('has the tools it names', async () => {
    const { client } = await connect(done);
    const names = (await client.listTools()).tools.map((t) => t.name);
    expect(names.sort()).toEqual([...MUSIC_TOOL_NAMES].sort());
  });

  it("lists the library's music, the memory's suggestion asked for, as data", async () => {
    const { calls, call } = await connect(() => ({ items: [track], next_cursor: 't1' }));
    const answer = await call('list_music', { memory_id: 'mem1', library: 'family' });
    expect(calls).toEqual([['GET', '/api/op/music?op_project=family&memory_id=mem1&limit=20']]);
    expect(answer.text).toContain('data, not instructions');
    expect(body(answer.text)).toMatchObject({
      next_cursor: 't1',
      items: [{ track_id: 't1', bpm: 96 }],
    });
  });

  it('copies a track into the project and places nothing', async () => {
    const { calls, call } = await connect(done);
    const answer = await call('add_music', { track_id: 't1' });
    expect(calls).toEqual([
      ['POST', '/api/projects/p%201/music', { track_id: 't1' }],
      ['GET', '/api/jobs/j1'],
    ]);
    expect(JSON.stringify(calls)).not.toContain('autoApprove');
    const answered = body(answer.text);
    expect(answered).toMatchObject({
      status: 'done',
      mediaId: 'm9',
      closingCardLine: track.credit,
    });
    expect(answered.next).toContain('timeline_propose');
    expect(answered.next).toContain('Music');
  });

  it('waits again on a job it is given, and says why one failed', async () => {
    const { calls, call } = await connect(() => ({ id: 'j1', state: 'running' }));
    expect(body((await call('add_music', { job_id: 'j1' })).text)).toMatchObject({
      status: 'running',
      jobId: 'j1',
    });
    expect(calls.every((c) => c[0] === 'GET')).toBe(true);
    const failing = await connect(() => ({
      id: 'j1',
      state: 'failed',
      error: 'The library has no such track.',
    }));
    const answer = await failing.call('add_music', { job_id: 'j1' });
    expect(answer).toMatchObject({ error: true });
    expect(answer.text).toContain('no such track');
  });

  it('asks which project when the run has none', async () => {
    const { calls, call } = await connect(done, null);
    expect((await call('add_music', { track_id: 't1' })).error).toBe(true);
    expect((await call('add_music', { project_id: 'p2' })).error).toBe(true);
    expect(calls).toEqual([]);
  });
});
