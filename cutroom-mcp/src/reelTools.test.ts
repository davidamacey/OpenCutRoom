import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { InMemoryTransport } from '@modelcontextprotocol/sdk/inMemory.js';
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { afterEach, describe, expect, it } from 'vitest';
import { ApiError, type CutroomApi } from './api.js';
import { REEL_TOOL_NAMES, registerReelTools } from './reelTools.js';
import type { ToolDeps } from './tools.js';

const open: Client[] = [];
afterEach(async () => void (await Promise.all(open.splice(0).map((c) => c.close()))));

const NAMES = [
  'beats',
  'gaps',
  'repeats',
  'near_copies',
  'words',
  'laughs',
  'loud',
  'noisy',
  'length',
  'short_shots',
];

/** A report with `found` findings in every check. */
const report = (found: number) => ({
  duration_s: 30,
  checks: NAMES.map((name) => ({
    name,
    status: found ? 'found' : 'passed',
    count: found,
    findings: Array.from({ length: found }, (_, i) => ({
      at_s: i + 0.25,
      by: 0.5,
      clips: [`clip_${i}`],
      media: [`m_${i}`],
    })),
  })),
  beat_offsets: Array.from({ length: found * 5 }, (_, i) => ({ at_s: i, off_s: 0.01 })),
});

async function connect(deps: Partial<ToolDeps>, answer: () => unknown = () => report(0)) {
  const asked: string[] = [];
  const api: CutroomApi = {
    get: async (path) => (asked.push(path), answer()),
    post: async () => {
      throw new Error('the check only reads');
    },
  };
  const server = new McpServer({ name: 'test', version: '1' });
  registerReelTools(server, { api, ...deps });
  const [local, remote] = InMemoryTransport.createLinkedPair();
  const client = new Client({ name: 'test', version: '1' });
  await server.connect(remote);
  await client.connect(local);
  open.push(client);
  const call = async (args: Record<string, unknown>) => {
    const result = await client.callTool({ name: 'reel_check', arguments: args });
    return {
      error: result.isError === true,
      text: (result.content as { text: string }[])[0]!.text,
    };
  };
  return { client, asked, call };
}

const body = (text: string) => JSON.parse(text.slice(text.indexOf('\n') + 1));

describe('reel_check', () => {
  it('is one tool that only reads', async () => {
    const { client } = await connect({ projectId: 'p1' });
    const { tools } = await client.listTools();
    expect(tools.map((t) => t.name)).toEqual([...REEL_TOOL_NAMES]);
    expect(tools[0]!.annotations?.readOnlyHint).toBe(true);
    expect(Object.keys(tools[0]!.inputSchema.properties ?? {})).toEqual([
      'target_s',
      'music_media_id',
    ]);
  });

  it("checks the run's mix with the target and the music given", async () => {
    const { asked, call } = await connect({ projectId: 'p 1', branch: 'Teaser & 9:16' });
    await call({ target_s: 30, music_media_id: 'mu' });
    expect(asked).toEqual([
      '/api/projects/p%201/reel-check?mix=Teaser+%26+9%3A16&music=mu&target_s=30',
    ]);
  });

  it('asks which project when none is selected', async () => {
    const { asked, call } = await connect({});
    expect((await call({})).error).toBe(true);
    await call({ project_id: 'p2' });
    expect(asked).toEqual(['/api/projects/p2/reel-check?']);
  });

  it('says that a check not done is not passed', async () => {
    const { call } = await connect({ projectId: 'p1' });
    const { text } = await call({});
    expect(text.split('\n')[0]).toContain('not_done was not made: never report it as passed');
    expect(body(text).checks.map((c: { name: string }) => c.name)).toEqual(NAMES);
  });

  it.each([9_000, 40_000])(
    'keeps every check and its count within %i characters',
    async (limit) => {
      const { call } = await connect({ projectId: 'p1', resultChars: limit }, () => report(40));
      const { text } = await call({});
      expect(text.length).toBeLessThanOrEqual(limit);
      const { checks } = body(text);
      expect(checks.map((c: { name: string; count: number }) => [c.name, c.count])).toEqual(
        NAMES.map((n) => [n, 40])
      );
      expect(checks[0].findings.length).toBeGreaterThan(0);
    }
  );

  it('passes on why the check could not be made', async () => {
    const { call } = await connect({ projectId: 'p1' }, () => {
      throw new ApiError('not_found: That mix is no longer in the project.', 404);
    });
    const result = await call({});
    expect(result).toEqual({
      error: true,
      text: 'not_found: That mix is no longer in the project.',
    });
  });
});
