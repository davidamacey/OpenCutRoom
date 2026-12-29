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

`--dev` puts `docker-compose.override.yml` in `COMPOSE_FILE`: debug logging, and the page (`frontend/build`) and skills (`skills/`) served from your checkout. After a page change, `./opencutroom.sh page` builds it, restarts the app and checks that the page answers (the server reads the page's script hashes when it starts, so a browser reload alone is not enough); after a skill changes, `./opencutroom.sh restart`. Server or engine changes need `./opencutroom.sh start --build`.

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

## The release number

`VERSION` is the one release number; the manifests, the lock files, the API contract, `setup-opencutroom.sh` and the documented installer address repeat it, and `tests/shell/test_version.sh` and `tests/shell/test_setup.sh` keep them equal. `scripts/release/bump_version.sh X.Y.Z` writes all of them and moves the `[Unreleased]` entries of `CHANGELOG.md` under the new version. It edits only the version lines (no lock file is resolved again) and commits nothing ([releasing](releasing.md)).

## This site

`docs-site/` is a Docusaurus site with its own `package.json`. See its `README.md` for the preview and build commands. A change to behaviour, a route, a setting or a command updates its page in the same change; the docs-vs-code hook checks that the links and `CUTROOM_` variables the pages name exist.

## End-to-end tests

The Playwright specs in `frontend/e2e/` drive every user journey against a real stack: sign-in, projects, import, playback, editing, the trim tools, tracks and markers, the inspector, export, Settings, the layout, fitting music, smooth slow motion and the styles page. A test also fails on any console error or failed request that `frontend/e2e/allowlist.json` does not explain.

```bash
scripts/e2e.sh                       # everything that needs no model and no Hearth
scripts/e2e.sh trim.spec.ts          # one file; arguments go to `playwright test`
CLAUDE_CODE_VERSION=latest E2E_ASSISTANT=1 scripts/e2e.sh   # also the assistant: Claude Code in the test image, the model key from .env
E2E_HEARTH=1 scripts/e2e.sh          # also generation, with the Hearth settings from .env
```

The script needs Docker, `engine/prepare.sh` run once, the frontend's `npm install` and a host user with id 1000. The browser is in a container too ([why](testing.md#browser-tests)); its image, about 2.5 GB, is downloaded and built the first time and after a Playwright update. The script starts its own stack with a new password, an empty data folder, a database of its own and the clips in `frontend/e2e/fixtures/` as media, runs the tests, then stops the stack and deletes the data. The report is in `.claude/tmp/e2e/report/` and the stack's log in `.claude/tmp/e2e/stack.log`.

| Setting | Meaning |
| --- | --- |
| `E2E_WORKERS` | How many tests a whole run does at once (default 4; `1` for one at a time). A run of chosen files is always one at a time. |
| `E2E_DATABASE` | `postgres` (the default, as a new install has it) or `sqlite`. |
| `E2E_PORT` | Host port of the test stack (default 5673). Set it while your own stack is running. |
| `E2E_IMAGE_VERSION` | Use the built image with this tag and skip the build. Without it the script builds the tag `e2e`. |
| `E2E_ASSISTANT`, `E2E_HEARTH` | `1` adds the specs that need a language model or Hearth, and the matching Compose file. |
| `E2E_LIBRARY`, `E2E_SPEAKERS`, `E2E_ENGINE`, `E2E_SEPARATION` | `1` adds the specs that need OpenProcessor, OpenSpeakers, the OpenTranscribe engine, or that engine with a separation model. The script does not set those services up: run `npm run test:e2e` in `frontend/` with `BASE_URL` and `E2E_PASSWORD` against your own stack. |
| `E2E_ENV_FILE` | The env file those two read (default `.env`). Docker Compose reads it; the script does not. |
| `CUTROOM_SUITE_NETWORK` | The Docker network Hearth is on, for `E2E_HEARTH=1` (default `open-suite`). |
