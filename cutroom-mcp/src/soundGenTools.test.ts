import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { afterEach, describe, expect, it } from 'vitest';
import type { CutroomApi } from './api.js';
import { registerSoundGenTools, SOUND_GEN_TOOL_NAMES } from './soundGenTools.js';
import type { ToolDeps } from './tools.js';

type Call = [method: string, path: string, body?: Record<string, unknown>];

const open: Client[] = [];
afterEach(async () => {
  await Promise.all(open.splice(0).map((c) => c.close()));
});

const made = {
  media_id: 'm9',
  change_id: 'ch1',
  model: 'ace',
  licence: { id: 'MIT', url: null, home_use_only: false },
  items: [{ media_id: 'm9', seconds: 20.02 }],
};

async function connect(result: unknown = made, more: Partial<ToolDeps> = {}, state = 'succeeded') {
  const calls: Call[] = [];
  const answer = (call: Call) => (calls.push(call), { id: 'j1', state, result });
  const api: CutroomApi = {
    get: async (path) => answer(['GET', path]),
    post: async (path, body) => ({ job: answer(['POST', path, body as Record<string, unknown>]) }),
  };
  const server = new McpServer({ name: 'test', version: '1' });
  let now = 0;
  const waiting = {
    now: () => now,
    sleep: async (ms: number) => void (now += ms),
    pollMs: 10,
    waitMs: 30,
  };
  registerSoundGenTools(server, { api, projectId: 'p1', waiting, ...more });
  const [local, remote] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'test', version: '1' });
  await server.connect(remote);
  await client.connect(local);
  open.push(client);
  const call = async (name: string, args: Record<string, unknown> = {}) => {
    const answered = await client.callTool({ name, arguments: args });
    const text = (answered.content as { text: string }[])[0]!.text;
    return {
      error: answered.isError === true,
      text,
      body: () => JSON.parse(text.slice(text.indexOf('\n') + 1)),
    };
  };
  return { client, calls, call };
}

describe('sound generation tools', () => {
  it('offers music values for music only, and a project only without one', async () => {
    const properties = async (client: Client) => {
      const { tools } = await client.listTools();
      expect(tools.map((t) => t.name).sort()).toEqual([...SOUND_GEN_TOOL_NAMES].sort());
      return Object.fromEntries(tools.map((t) => [t.name, Object.keys(t.inputSchema.properties!)]));
    };
    const withProject = await properties((await connect()).client);
    expect(withProject.generate_music).toEqual(
      expect.arrayContaining(['bpm', 'key', 'lyrics', 'at'])
    );
    expect(withProject.generate_sound_effect).not.toEqual(expect.arrayContaining(['bpm']));
    expect(withProject.generate_music).not.toContain('project_id');
    expect(
      (await properties((await connect(made, { projectId: undefined })).client)).generate_music
    ).toContain('project_id');
  });

  it("asks for music in the run's mix and never approves the change itself", async () => {
    const { calls, call } = await connect(made, { branch: '9:16' });
    const result = await call('generate_music', {
      prompt: 'calm piano',
      seconds: 20,
      at: 3,
      bpm: 90,
    });
    expect(calls[0]).toEqual([
      'POST',
      '/api/projects/p1/gen/sound',
      { prompt: 'calm piano', seconds: 20, at: 3, bpm: 90, sound: 'music', branch: '9:16' },
    ]);
    expect(JSON.stringify(calls)).not.toContain('autoApprove');
    expect(result.body()).toMatchObject({
      status: 'done',
      mediaId: 'm9',
      changeId: 'ch1',
      licence: 'MIT',
    });
    expect(result.body().next).toMatch(/waits for the editor's review/i);
  });

  it('without a time leaves the placing to a proposal, and passes on a home-only licence', async () => {
    const home = { ...made, change_id: null, licence: { id: 'Community', home_use_only: true } };
    const { calls, call } = await connect(home);
    const result = await call('generate_sound_effect', { prompt: 'rain on a tent', seconds: 5 });
    expect(calls[0]![2]).toMatchObject({ sound: 'sound_effect' });
    expect(result.body()).not.toHaveProperty('changeId');
    expect(result.body().next).toMatch(/timeline_propose.*home use only/i);
  });

  it('starts nothing without a length and waits for a running job by id', async () => {
    const { calls, call } = await connect(made, {}, 'running');
    const missing = await call('generate_music', { prompt: 'calm piano' });
    expect(missing).toMatchObject({ error: true });
    expect(missing.text).toContain('seconds');
    expect(calls).toEqual([]);
    const running = await call('generate_sound_effect', { job_id: 'j1' });
    expect(JSON.parse(running.text)).toMatchObject({ status: 'running', jobId: 'j1' });
    expect(JSON.parse(running.text).next).toContain('generate_sound_effect');
    expect(calls.every(([method]) => method === 'GET')).toBe(true);
  });
});
