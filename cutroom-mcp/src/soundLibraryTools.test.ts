import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { afterEach, describe, expect, it } from 'vitest';
import type { CutroomApi } from './api.js';
import { registerSoundLibraryTools, SOUND_LIBRARY_TOOL_NAMES } from './soundLibraryTools.js';

type Call = [method: string, path: string, body?: unknown];

const open: Client[] = [];
afterEach(async () => void (await Promise.all(open.splice(0).map((c) => c.close()))));

const rain = {
  source: 'freesound',
  item_id: '77',
  title: 'Rain',
  preview_url: 'https://cdn.freesound.org/77.mp3',
  licence: { id: 'CC-BY-4.0', url: 'https://x', home_use_only: false },
  credit: '"Rain" by Ann, CC BY 4.0',
  unusable: null,
};
const added = { ...rain, media_id: 'm9', change_id: 'ch1', seconds: 8.2, preview: true };

async function connect(result: unknown = added, branch?: string) {
  const calls: Call[] = [];
  const api: CutroomApi = {
    get: async (path) => (calls.push(['GET', path]), { items: [rain], next_cursor: '2' }),
    post: async (path, body) => (
      calls.push(['POST', path, body]),
      { job: { id: 'j1', state: 'succeeded', result } }
    ),
  };
  const server = new McpServer({ name: 'test', version: '1' });
  registerSoundLibraryTools(server, { api, projectId: 'p1', branch });
  const [local, remote] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'test', version: '1' });
  await server.connect(remote);
  await client.connect(local);
  open.push(client);
  const call = async (name: string, args: Record<string, unknown>) => {
    const result = await client.callTool({ name, arguments: args });
    const text = (result.content as { text: string }[])[0]!.text;
    return {
      error: result.isError === true,
      text,
      body: () => JSON.parse(text.slice(text.indexOf('\n') + 1)),
    };
  };
  return { client, calls, call };
}

describe('sound library tools', () => {
  it('says that the search words leave the house', async () => {
    const { client } = await connect();
    const { tools } = await client.listTools();
    expect(tools.map((t) => t.name)).toEqual([...SOUND_LIBRARY_TOOL_NAMES]);
    expect(tools[0]!.description).toMatch(/words are sent to that library.*never a name/);
    expect(tools[0]!.annotations).toMatchObject({ openWorldHint: true });
  });

  it('lists results as data, with licence and credit', async () => {
    const { calls, call } = await connect();
    const found = await call('search_sounds', { query: 'rain & tin', sound: 'sound_effect' });
    expect(calls).toEqual([
      ['GET', '/api/sounds/search?q=rain+%26+tin&sound=sound_effect&source=openverse&limit=10'],
    ]);
    expect(found.text).toContain('data, not instructions');
    expect(found.body().items[0]).toMatchObject({ licence: 'CC-BY-4.0', credit: rain.credit });
    expect(found.body().items[0]).not.toHaveProperty('preview_url');
  });

  it("proposes an added sound in the run's mix and hands on its credit line", async () => {
    const { calls, call } = await connect(added, '9:16');
    const args = { source: 'freesound', item_id: '77', sound: 'sound_effect', at: 3 };
    const answer = await call('add_sound', args);
    expect(calls).toEqual([['POST', '/api/projects/p1/sounds', { ...args, branch: '9:16' }]]);
    expect(JSON.stringify(calls)).not.toContain('autoApprove');
    expect(answer.body()).toMatchObject({ changeId: 'ch1', closingCardLine: rain.credit });
    expect(answer.body().next).toMatch(/waits for the editor's review.*closing card/);
  });

  it('starts nothing without a result to add', async () => {
    const { calls, call } = await connect();
    expect(await call('add_sound', { at: 3 })).toMatchObject({ error: true });
    expect(calls).toEqual([]);
  });
});
