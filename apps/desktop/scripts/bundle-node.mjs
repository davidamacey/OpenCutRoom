// Bundles the assistant host (Scarlet's apps/agent) and cutroom-mcp into one ES module each for the desktop package,
// which ships Node but no node_modules. The folders mirror what cutroom looks for in a Scarlet tree.
//
// Usage: node apps/desktop/scripts/bundle-node.mjs <resources folder>
// Needs engine/.scarlet built (engine/prepare.sh) and cutroom-mcp's dependencies installed.
import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const scarlet = join(repo, "engine/.scarlet");
const out = process.argv[2];
if (!out) {
  console.error("usage: bundle-node.mjs <resources folder>");
  process.exit(2);
}
// The bundler Scarlet's engine is already built with (apps/server/scripts/build-sea.mjs).
const { build } = createRequire(join(scarlet, "apps/server/package.json"))("esbuild");

// @scarlet/mcp's cli.js starts Scarlet's own MCP server when it is the program's entry, which it decides by comparing
// its URL with argv[1]. Inside one bundle every module has the bundle's URL, so a bundled copy must be told it is not.
const mcpCliAsLibrary = {
  name: "mcp-cli-as-library",
  setup(plugin) {
    plugin.onLoad({ filter: /packages[/\\]mcp[/\\]dist[/\\]cli\.js$/ }, async ({ path }) => {
      const source = await readFile(path, "utf8");
      if (!source.includes("import.meta.url")) throw new Error(`${path} no longer tests import.meta.url; check this plugin`);
      return { contents: source.replaceAll("import.meta.url", '"scarlet-mcp:bundled"'), loader: "js" };
    });
  },
};

async function bundle(entry, root, file) {
  const outfile = join(out, root, file);
  await build({
    entryPoints: [entry],
    outfile,
    bundle: true,
    platform: "node",
    target: "node24",
    format: "esm",
    legalComments: "none",
    logLevel: "warning",
    // ws tries these optional native speed-ups and works without them.
    external: ["bufferutil", "utf-8-validate"],
    // CommonJS dependencies call require(), which an ES module lacks.
    banner: { js: 'import { createRequire as bundleRequire } from "node:module"; const require = bundleRequire(import.meta.url);' },
    plugins: [mcpCliAsLibrary],
  });
  writeFileSync(join(out, root, "package.json"), '{ "type": "module" }\n');
  // The native helper @scarlet/mcp finds beside itself (workspace-files.js).
  mkdirSync(join(dirname(outfile), "../dist"), { recursive: true });
  const helper = process.platform === "win32" ? "scarlet-artifacts.exe" : "scarlet-artifacts";
  copyFileSync(join(scarlet, "packages/mcp/dist", helper), join(dirname(outfile), "../dist", helper));
}

await bundle(join(scarlet, "apps/agent/dist/cli.js"), "scarlet/apps/agent", "dist/cli.js");
await bundle(join(repo, "cutroom-mcp/src/index.ts"), "mcp", "dist/index.js");
