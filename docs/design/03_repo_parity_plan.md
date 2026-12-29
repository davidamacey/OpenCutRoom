# Repo parity with OpenAudio and OpenSpeakers

**Status (2026-12-28):** built. §3 is as of 2026-12-23: since 0.1.0 there is a published image and a one-line installer, and a new install now has a PostgreSQL container and a `database` command.

The owner wants OpenCutRoom's top-level commands, setup flow, compose overlays and docs site to match the two sibling
apps that are at or near release: `OpenAudio` (v0.2.0) and `open_speakers` (OpenSpeakers v0.3.0). Both checkouts are
read-only references. This plan records the comparison (2026-12-23), what changes here, and what stays different on
purpose. Lane: `repo-parity`.

## 1. Comparison

| Item | OpenAudio | OpenSpeakers | OpenCutRoom before | Action |
| --- | --- | --- | --- | --- |
| One command script | `openaudio.sh` | `openspeakers.sh` | `opencutroom.sh` with `up`, `down`, `logs`, `status`, `update` | align the command names (§2.1) |
| Shared shell functions | `scripts/common.sh` | `scripts/lib/env.sh` | none | add `scripts/common.sh` (OpenAudio's shape) |
| First-run setup | `setup-openaudio.sh` | `setup-openspeakers.sh` | none (`cp .env.example .env` by hand) | add `setup-opencutroom.sh` (§2.2) |
| `VERSION`, `CHANGELOG.md`, `LICENSE`, `SECURITY.md` | yes | yes | yes | keep |
| `CONTRIBUTING.md` | docs-site page only | yes (licensing, how to contribute, setup, code of conduct) | yes, other order | reorder to OpenSpeakers' sections |
| `CODE_OF_CONDUCT.md` | no | linked | yes | keep |
| `docker-compose.override.yml` | tracked dev overlay | tracked dev overlay | git-ignored, `docker-compose.override.example.yml` tracked | track it as the dev overlay (§2.3) |
| `docker-compose.prod.yml` | published images | published images | none | add (§2.3) |
| `docker-compose.gpu.yml` | in the base file | yes | yes | keep |
| `docker-compose.openwebui.yml` | joins Open WebUI's network | joins Open WebUI's network | Open WebUI reached through the suite file | add (§2.3) |
| Other overlays | none | `multigpu`, `offline` | `suite`, `audio`, `sandbox`, `test` | keep ours: their concepts do not exist there |
| `COMPOSE_FILE` in `.env.example` | set, uncommented | set | commented out | set it, so the tracked override is never loaded by accident |
| Shell tests | `tests/shell/*.sh` with a fake `docker` | none | `engine/prepare_test.sh`, `docker/entrypoint_test.sh` | add `tests/shell/` like OpenAudio's (§2.4) |
| Docusaurus | 3.10.2, faster, mermaid, same `docusaurus.config.ts` | same | same (copied earlier) | keep |
| Docs sidebar | Getting Started, Installation, User Guide, Integrations, API Reference, Configuration, Operations, Models, Architecture, Developer Guide, FAQ, About | similar, with Guides | no Quick start, API Reference, FAQ, upgrading, second instance, testing, releasing | fill the page set (§2.5) |
| Docs CI | `docs.yml` (Pages) | `docs.yml`, `docs-links.yml` | `docs.yml`; the docs-vs-code hook covers links | keep |
| Image CI | build-push script | release workflow | `image.yml` builds and gates with Trivy, does not push | keep; publishing belongs to the release round |
| README order | What it does, Requirements, Install, First start, …, Update, Backup and restore, Uninstall, A second instance, Development | Quick start, Compose files, …, Development, Contributing | What it does, Requirements, Install, First start, GPU and suite, Security, Update and backup, Development, Licence | OpenAudio's order (§2.6) |
| One-line installer (`curl … \| bash`) | yes | yes | no | not yet: no image is published (§3) |

## 2. Changes

### 2.1 `opencutroom.sh`

Same names as `openaudio.sh` for the same actions, one service (`app`):

| Command | Does |
| --- | --- |
| `start [--build]` | `docker compose up -d --wait`; prints the address |
| `stop` | `docker compose down` (data kept) |
| `restart` | stop, then start (not `compose restart`, as in OpenAudio) |
| `status` | `docker compose ps` |
| `logs [service]` | follow the logs |
| `health` | the app container's state and health; exit 1 when not `running healthy` |
| `build [args]` | `docker compose build` |
| `update` | published images: `docker compose pull`; a checkout: `docker compose build --pull`; then start |
| `backup` | stops the app, writes `backups/opencutroom_<time>.tar.gz` of the data folder (no `tmp/`, no `home/.cache/`) through the image's `tar`, so a host user other than 1000 can run it; copies `.env` beside it (0600); starts again if it was running |
| `restore FILE` | asks, stops, empties the data folder and unpacks FILE into it, starts |
| `shell` | `bash` in the app container |
| `clean` | this project's stopped containers and dangling images |
| `purge` | asks, removes the containers; the data folder is a host folder and is never deleted by the script |
| `help` | usage |

`up` and `down` stay as the old names of `start` and `stop` (one line each, listed in the help), because lanes and
notes still call them.

Not taken: `db` (SQLite in the data folder: `backup` covers it), `models` and `samples` (no model store), `push` (the
release round publishes), `workers`, `test`, `gpu` (OpenSpeakers' many workers).

### 2.2 `setup-opencutroom.sh`

OpenAudio's flow, adapted:

1. Options: `--dev`, `--build` (default for a new `.env` until an image is published), `--prod` (published images),
   `--yes`, `--env-only`, `--new-password`, `--help`.
2. Needs a clone (`docker-compose.yml`, `.env.example`, `scripts/common.sh` beside it).
3. `.env` from `.env.example` with umask 077 when missing; an existing one is kept.
4. Settings of `.env.example` given in the environment are written to `.env` (as OpenAudio's `apply_environment`).
5. `COMPOSE_FILE`: the mode file (`override` or `prod`) replaces the other; extra overlays already listed stay.
6. `CUTROOM_PASSWORD`: generated (24 random bytes, hex) when empty and no `CUTROOM_PASSWORD_FILE`, or with
   `--new-password`. Never printed: the script says it is in `.env`.
7. `CUTROOM_DATA_DIR` and `CUTROOM_MEDIA_DIR`: while they hold the `.env.example` placeholder, asked, default `./data`
   and `./media` (both git-ignored), written as absolute paths.
8. Folders: data folder created 0700; `chown 1000:1000` when run as root; otherwise a warning with the
   `install -d -o 1000 -g 1000 -m 700` line when the owner is not 1000. The media folder is created if missing.
9. Docker: `docker`, the daemon and `docker compose` (skipped with `--env-only`).
10. GPU: NVIDIA driver and Docker's nvidia runtime → offer `docker-compose.gpu.yml`; otherwise say renders use the CPU.
11. Disk: free space where the data folder is; warn under 20 GB.
12. Suite: when the network `CUTROOM_SUITE_NETWORK` (default `open-suite`) exists, offer `docker-compose.suite.yml`.
13. Report `.env` keys that `.env.example` does not name.
14. Build (or pull with `--prod`) when confirmed; then "start with `./opencutroom.sh start`".

### 2.3 Compose overlays

- `docker-compose.override.yml` (renamed from `docker-compose.override.example.yml`, now tracked): development, debug
  logging, the host's `frontend/build` over `/app/static` and `skills/` over `/app/skills`, read-only.
- `docker-compose.prod.yml`: `build: !reset null`, `pull_policy: missing` for `app`; the tag is `VERSION`, which
  `opencutroom.sh` exports.
- `docker-compose.openwebui.yml`: `app` joins `CUTROOM_OPENWEBUI_NETWORK` with the alias
  `${COMPOSE_PROJECT_NAME}-app`, for the `/tools` server.
- `.env.example`: `COMPOSE_FILE=docker-compose.yml` uncommented, with the other combinations listed;
  `CUTROOM_OPENWEBUI_NETWORK` added.
- `.gitignore`: drop `docker-compose.override.yml`; add `backups/` and `media/`.

Checked with `docker compose config -q` for each overlay on the base, and for the documented combinations.

### 2.4 Tests

`tests/shell/lib.sh` (assertions, a fake `docker` and `nvidia-smi`, a project copy), `test_common.sh`
(`get_env_value`/`set_env_value`, `generate_password`), `test_setup.sh` (new `.env`, password generated and not
printed, kept on a second run, `--new-password`, environment settings applied, modes, folder mode 0700, GPU and suite
offers, unused keys), `test_opencutroom.sh` (each command's compose call, health exit code, update by mode, aliases).
They join the unit tier in `scripts/guards/tiers.toml` and a pre-commit hook that runs on the scripts they cover.

### 2.5 Docs site

Sidebar in OpenAudio's order; AI Providers stays where OpenAudio has Models. Pages added or reshaped:

- Getting started: `quick-start` (setup script, start, sign in).
- Installation: `install` (renamed from `docker`), `security` (from `SECURITY.md`).
- API reference: `overview` (sign-in, cookie session, `/openapi.json`, `/engine`, `/tools`), `routes` (the committed
  `crates/cutroom-server/openapi.json`, by tag).
- Configuration: `environment-variables` (adds `CUTROOM_OPENWEBUI_NETWORK`), `compose-files`, `app-settings` (the
  Settings page).
- Integrations: `suite`, `open-webui` (from `docs/integrations/openwebui.md`).
- Operations: `commands`, `update`, `backup-restore`, `uninstall`, `second-instance`, `troubleshooting`
  (`backup-and-update` split into the first four).
- Developer guide: `development`, `testing`, `api-types`, `releasing`, `contributing`.
- `faq`.

Every route, setting and command a page names exists; the docs-vs-code hook checks links and `CUTROOM_` variables.

### 2.6 README, SECURITY.md, CONTRIBUTING.md

README in OpenAudio's order: What it does, Requirements, Install (setup script), First start, GPU, suite and Open WebUI
(our "Models" equivalent), Update, Backup and restore, Uninstall, A second instance, Security, Development, Licence.
SECURITY.md gains OpenSpeakers' "Scope" section. CONTRIBUTING.md takes OpenSpeakers' section order.

## 3. Deliberately different

- **No Python.** Their setup scripts call Python helpers (`model_store.py`, `download-samples.py`); ours is bash only,
  and the guards in `scripts/guards/` remain the only Python files.
- **No one-line installer and no published images yet.** `setup-opencutroom.sh` needs a clone and builds by default.
  At the first release: publish `davidamacey/opencutroom`, make `--prod` the default for a new `.env`, and add the
  `curl … | bash` path with a pinned tag like OpenAudio's `STANDALONE_FILES`.
- **One container, SQLite in a host folder.** No `db` command and no named volumes: `backup` and `restore` work on
  `CUTROOM_DATA_DIR`, and `purge` never deletes that host folder.
- **Overlays only we have:** `suite` (the suite network), `audio` (shared folder with the audio engine), `sandbox`
  (assistant shell sandbox, off), `test` (AI tests' API key).
- **Desktop app** (Tauri): its own docs page and `scripts/build_desktop.*`; the siblings have none.
- **Variable prefix** `CUTROOM_` everywhere, so the docs-vs-code guard can check them; hence
  `CUTROOM_OPENWEBUI_NETWORK` rather than `OPENWEBUI_NETWORK`.

## 4. Verification

- `shellcheck` and `shfmt` (the hook settings) on every script; the shell tests green, each seen red first.
- `docker compose --env-file /dev/null config -q` for every overlay on the base and for the combinations named in the
  docs.
- docs-site `npm run typecheck` and `npm run build` in a scratch copy under `.claude/tmp/` (onBrokenLinks throws).
- Guards (`check_docs_vs_code.py`, `check_tier_matrix.py`, `check_file_size.py`), hooks on the touched files.
