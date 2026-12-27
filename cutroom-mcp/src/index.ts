#!/usr/bin/env node
/** cutroom-mcp: started by Scarlet's assistant host through SCARLET_MCP_CLI, in place of Scarlet's own MCP server. */
import { markReady, parseArgs } from '@scarlet/mcp/cli';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { createCutroomServer } from './server.js';

async function main(): Promise<void> {
  const opts = parseArgs(process.argv.slice(2));
  const server = await createCutroomServer(opts);
  const transport = new StdioServerTransport();
  await server.connect(transport);
  if (process.env.SCARLET_READY_FILE) markReady(transport, process.env.SCARLET_READY_FILE);
  process.stdin.once('end', () => {
    void server.close().catch((err) => console.error('[cutroom-mcp] close:', err));
  });
  // stdout carries the protocol; everything else goes to stderr.
  console.error(
    `[cutroom-mcp] connected: ${opts.task ? `task ${opts.task}` : 'no task'} -> ${opts.server}`
  );
}

main().catch((err) => {
  console.error(`[cutroom-mcp] ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
});
