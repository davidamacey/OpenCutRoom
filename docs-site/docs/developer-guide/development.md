# Development

## Set up

You need Rust, Node 24 with npm, Docker, and Python 3 only to run the commit hooks. The full list and the hook setup are in [contributing](contributing.md).

```bash
engine/prepare.sh                      # builds Scarlet at its pin into engine/.scarlet (git-ignored)
(cd frontend && npm ci)
(cd cutroom-mcp && npm ci)
./setup-opencutroom.sh --dev
(cd frontend && npm run build)
./opencutroom.sh start --build
```

`--dev` puts `docker-compose.override.yml` in `COMPOSE_FILE`: debug logging, and the page (`frontend/build`) and skills (`skills/`) served from your checkout. After `npm run build` in `frontend/`, reload the browser; after a skill changes, `./opencutroom.sh restart`. Server or engine changes need `./opencutroom.sh start --build`.

## Layout

| Path | What |
| --- | --- |
| `crates/` | Rust workspace: `cutroom-core`, `-engine`, `-suite`, `-gen`, `-server` (the `cutroom` binary) and more |
| `frontend/` | SvelteKit interface, Svelte 5 runes and TypeScript |
| `cutroom-mcp/` | Scarlet's tool server for the assistant, plus OpenCutRoom's tools |
| `engine/` | the Scarlet pin, `prepare.sh`, patches, the check of copied files |
| `apps/desktop/` | the Tauri desktop app |
| `skills/` | OpenCutRoom's skills, seeded beside Scarlet's |
| `scripts/` | `common.sh` for the top-level scripts, the hook guards, release and desktop build scripts |
| `docs/design/` | the plan and design notes |
| `docs-site/` | this site |

## Rust builds

Point each build at its own ignored target folder, so builds in different checkouts do not fight:

```bash
CARGO_TARGET_DIR=.claude/tmp/cargo-target/main cargo check --workspace
```

## This site

`docs-site/` is a Docusaurus site with its own `package.json`. See its `README.md` for the preview and build commands. A change to behaviour, a route, a setting or a command updates its page in the same change; the docs-vs-code hook checks that the links and `CUTROOM_` variables the pages name exist.
