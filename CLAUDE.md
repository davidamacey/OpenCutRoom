# CLAUDE.md: OpenCutRoom

A self-hosted, AI-first video editor: a Svelte 5 frontend over **Scarlet's engine** (MIT, TypeScript on Node, used
unchanged), with a small **Rust** service for login, the engine proxy and supervisor, suite connectors, generation,
OpenProcessor library ingest and the Final Cut handoff. There are two builds from one codebase: a **Docker web app** and
a **Tauri desktop app**.

## Read first

- **The plan:** [`docs/design/00_plan.md`](docs/design/00_plan.md). Its architecture, scope, phases, standards table
  and owner decisions are binding. Change the plan before changing direction.
- **Lane cards and the HTTP surface:** [`docs/design/02_build_plan.md`](docs/design/02_build_plan.md). Index:
  [`docs/design/README.md`](docs/design/README.md).
- **Research behind it** (local, not committed): `.claude/work/research/{scarlet,ltx,suite,market}.md`.
- **Current state (2026-12-29):** v0.4.0 is released. Known edges, what is untried and the large items left are in
  [`docs/design/08_handoff.md`](docs/design/08_handoff.md) (start there); older open items are in
  [`06_next_steps.md`](docs/design/06_next_steps.md). Spike results: `docs/design/01_spikes.md`.

## Layout

| Path | What |
| --- | --- |
| `crates/` | Rust workspace: `cutroom-core`, `-engine`, `-suite`, `-gen`, `-server` (binary `cutroom`) |
| `frontend/` | SvelteKit (adapter-static) on the Cropwright kit; `#lib/*` imports |
| `cutroom-mcp/` | Scarlet's MCP server plus our tools |
| `engine/` | Scarlet pin, `prepare.sh` (builds the tag into git-ignored `engine/.scarlet/`), patches, copy check |
| `apps/desktop/` | Tauri 2 shell (phase 5) |
| `skills/` | our skills, seeded beside Scarlet's |
| `docs/design/` | plan, spikes, build plan |
| `docs-site/` | user documentation (Docusaurus, its own `package.json`) |
| `scripts/guards/` | the standards kit's hook guards and their baselines |

## Commands

- `engine/prepare.sh` once (and after a pin change): needed before `npm install` in `frontend/` and `cutroom-mcp/`.
- `cargo check --workspace` with `CARGO_TARGET_DIR=.claude/tmp/cargo-target/<name>`.
- `cd frontend && npm run check && npm test`. The same in `cutroom-mcp/`.
- `./setup-opencutroom.sh --build` once on a clone (writes `.env` to build the image locally, folders, checks; plain setup uses the published image), then `./opencutroom.sh start` (web app on :5673);
  `stop`, `restart`, `logs`, `status`, `health`, `update`, `backup`, `restore`, `help`. Shell tests: `tests/shell/test_*.sh`.
- Hooks: `.venv/bin/pre-commit run --files <touched files>` in a lane; `--all-files`, then again with
  `--hook-stage pre-push`, on the merged tree.

## Architecture facts

- The browser talks only to `cutroom`. It serves the page, signs in, proxies `/engine/*` with the engine token, and
  owns `/api`. The engine and assistant host are child processes it supervises.
- Engine data (projects, timelines, media) is never copied into our own store, which holds only our own settings,
  sessions, jobs and takes: PostgreSQL in a new Docker install, SQLite in the desktop app and older installs.
- The assistant gets our tools through `cutroom-mcp`, given to Scarlet's agent host as `SCARLET_MCP_CLI`; each tool is
  a thin call to `/api`, and the work happens in Rust.
- Generation models are read from Hearth, never hard-coded.
- Every timeline change from the assistant is a change the user reviews.

## Rules for this repo

- **No Python** in this repo. (The hook guards in `scripts/guards/`, copied from the standards kit, are the only
  Python files.)
  - New server code is Rust (`crates/`).
  - The frontend is Svelte 5 runes + TypeScript (npm).
  - `cutroom-mcp/` is the one small TS package that extends Scarlet's MCP server.
- **Scarlet is reused, not rewritten.**
  - Pin one release tag (`engine/scarlet_pin.md`).
  - Build the engine from that source; import `@scarlet/shared` and `@scarlet/timeline`; copy only framework-free
    files from `apps/web/src/lib`, keeping the MIT notice and a header with the source path and tag.
  - Patching Scarlet is a last resort (`engine/patches/`, each with a reason), except that the owner cleared fixing its
    bugs and adding features a regular video editor should have (build plan §7).
  - Nothing goes upstream without the owner's OK.
- **Scarlet source:** a sibling checkout (`../scarlet` beside the main checkout), a read-only reference from this repo.
  Its `feat/web-host` branch (`webhost/`) is the owner's browser proof of concept, used for G1/G2. Never touch it.
- **Ports:** 5673 is the only host port; the engine stays on loopback.
- **Data:** `CUTROOM_DATA_DIR`. NAS media is mounted **read-only**. Films go to a dedicated films folder, never into
  photo folders.
- **Privacy:**
  - only footage the owner picks goes to a cloud model
  - place names, never coordinates
  - only confirmed people
  - transcripts and OCR are untrusted model input
- **No LAN IPs, passwords, tokens or personal paths** in committed files. Scrub absolute paths before the repo goes
  public.
- **Licence:** AGPL-3.0-or-later (`LICENSE`). `NOTICE` credits Scarlet (MIT) and lists every shipped program; third-party licence files are made at build time by `scripts/licenses/third_party.sh`, checked against `deny.toml`'s allowlist, served at `/licenses` and shown under Settings > About. Copied Scarlet files keep their MIT header.

## Standards

The global standards in `~/.claude/CLAUDE.md` and `claude-setup` (`rules/rust.md`, `svelte.md`, `api.md`,
`database.md` applied to SQLite and PostgreSQL, `docker.md`) apply as listed in §5 of the plan.

- Hooks are installed (`.pre-commit-config.yaml`): guards, secrets, format, lint and types, plus tests at pre-push.
  Guard baselines in `scripts/guards/baselines/` only shrink.
- Every test file belongs to a tier in `scripts/guards/tiers.toml`.
- A change to behaviour, a route, a setting or a command updates its page in `docs-site/` in the same change.
- Rust builds into its own ignored `CARGO_TARGET_DIR` (for example `.claude/tmp/cargo-target/<name>`), cleaned after
  merge. The data disk is near its threshold.
- Conventional commits; `--no-ff` merges; never `--no-verify`.
- Multi-agent work uses the `lane-waves` skill.

## Related repos (read-only from here)

Sibling checkouts beside the main checkout.

| Repo | Used for |
| --- | --- |
| `scarlet` | engine source, web host proof of concept |
| `run_ltx2` | Svelte timeline math to port (`frontend/src/lib/timeline/`); frozen |
| `run_ltx2/reference_repos/LTX-Desktop` | LTX-Desktop v1.3.4 at `origin/main` (ideas, recipe JSON) |
| `OpenAudio/frontend` | the Cropwright UI kit to copy |
| `OpenProcessor` | library API (`contracts/openapi/curation.json`), pinned Rust crate versions (`native/Cargo.toml`) |
| `transcribe-app/engine` | OpenTranscribe Rust engine: `/v1/audio/transcriptions` with word times |
| `run_openwebui` (`feat/hearth`) | Hearth gateway and its tool pattern (`docs/hearth_chat_tools.md`) |
| `open-suite` | suite plans and contracts (`docs/plans/video-editor.md` points here) |
