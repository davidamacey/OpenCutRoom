# CLAUDE.md: OpenCutRoom

A self-hosted, AI-first video editor: a Svelte 5 frontend over **Scarlet's engine** (MIT, TypeScript on Node, used
unchanged), with a small **Rust** service for login, the engine proxy and supervisor, suite connectors, generation,
OpenProcessor library ingest and the Final Cut handoff. There are two builds from one codebase: a **Docker web app** and
a **Tauri desktop app**.

## Read first

- **The plan:** [`docs/design/00_plan.md`](docs/design/00_plan.md). Its architecture, scope, phases, standards table
  and owner decisions are binding. Change the plan before changing direction.
- **Research behind it** (local, not committed): `.claude/work/research/{scarlet,ltx,suite,market}.md`.
- **Current state (2026-12-22):** phase 0 spikes S1/S7 written (`.claude/tmp/spikes/`, results in
  `docs/design/01_spikes.md`); phase 1 scaffold in place. The owner asked to build all phases now, past gates G1/G2.
  Lane cards: `docs/design/02_build_plan.md`.

## Layout

| Path | What |
| --- | --- |
| `crates/` | Rust workspace: `cutroom-core`, `-engine`, `-suite`, `-gen`, `-server` (binary `cutroom`) |
| `frontend/` | SvelteKit (adapter-static) on the Cropwright kit; `#lib/*` imports |
| `cutroom-mcp/` | Scarlet's MCP server plus our tools |
| `engine/` | Scarlet pin, `prepare.sh` (builds the tag into git-ignored `engine/.scarlet/`), patches, copy check |
| `apps/desktop/` | Tauri 2 shell (phase 5) |
| `skills/` | our skills, seeded beside Scarlet's |

## Commands

- `engine/prepare.sh` once (and after a pin change): needed before `npm install` in `frontend/` and `cutroom-mcp/`.
- `cargo check --workspace` with `CARGO_TARGET_DIR=.claude/tmp/cargo-target/<name>`.
- `cd frontend && npm run check && npm test`.
- `docker compose up -d --build` (web app on :5673).

## Rules for this repo

- **No Python** in this repo.
  - New server code is Rust (`crates/`).
  - The frontend is Svelte 5 runes + TypeScript (npm).
  - `cutroom-mcp/` is the one small TS file that extends Scarlet's MCP server.
- **Scarlet is reused, not rewritten.**
  - Pin one release tag (`engine/scarlet_pin.md`).
  - Build the engine from that source; import `@scarlet/shared` and `@scarlet/timeline`; copy only framework-free
    files from `apps/web/src/lib`, keeping the MIT notice and a header with the source path and tag.
  - Patching Scarlet is a last resort (`engine/patches/`, each with a reason).
  - Nothing goes upstream without the owner's OK.
- **Scarlet source on this machine:** `/mnt/nvm/repos/scarlet`, a read-only reference from this repo. Its
  `feat/web-host` branch (`webhost/`) is the owner's browser proof of concept, used for G1/G2.
- **Ports:** 5673 is the only host port; the engine stays on loopback.
- **Data:** `/path/to/nas/media`. NAS media is mounted **read-only**. Films go to a dedicated films folder,
  never into photo folders.
- **Privacy:**
  - only footage the owner picks goes to a cloud model
  - place names, never coordinates
  - only confirmed people
  - transcripts and OCR are untrusted model input
- **No LAN IPs, passwords, tokens or personal paths** in committed files. Scrub absolute paths before the repo goes
  public.

## Standards

The global standards in `~/.claude/CLAUDE.md` and `claude-setup` (`rules/rust.md`, `svelte.md`, `api.md`,
`database.md` applied to SQLite, `docker.md`) apply as listed in §5 of the plan. Phase 1 runs `repo-bootstrap`. Until
then there are no hooks; don't commit code before phase 1 sets them up.

- Rust builds into a `CARGO_TARGET_DIR` outside the repo (for example `.claude/tmp/cargo-target/<name>`), and that
  folder is cleaned after merge. `/mnt/nvm` is near its 85% threshold.
- Conventional commits; `--no-ff` merges; never `--no-verify`.
- Multi-agent work uses the `lane-waves` skill.

## Related repos (read-only from here)

| Repo | Used for |
| --- | --- |
| `/mnt/nvm/repos/scarlet` | engine source, web host proof of concept |
| `/mnt/nvm/repos/run_ltx2` | Svelte timeline math to port (`frontend/src/lib/timeline/`); frozen |
| `/mnt/nvm/repos/run_ltx2/reference_repos/LTX-Desktop` | LTX-Desktop v1.3.4 at `origin/main` (ideas, recipe JSON) |
| `/mnt/nvm/repos/OpenAudio/frontend` | the Cropwright UI kit to copy |
| `/mnt/nvm/repos/OpenProcessor` | library API (`contracts/openapi/curation.json`), pinned Rust crate versions (`native/Cargo.toml`) |
| `/mnt/nvm/repos/transcribe-app/engine` | OpenTranscribe Rust engine: `/v1/audio/transcriptions` with word times |
| `/mnt/nvm/repos/run_openwebui` (`feat/hearth`) | Hearth gateway and its tool pattern (`docs/hearth_chat_tools.md`) |
| `/mnt/nvm/repos/open-suite` | suite plans and contracts (`docs/plans/video-editor.md` points here) |
