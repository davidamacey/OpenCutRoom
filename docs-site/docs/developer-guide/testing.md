# Testing

Every test file belongs to a tier in `scripts/guards/tiers.toml`; a hook fails when one does not.

| Tier | Runs | Needs |
| --- | --- | --- |
| unit | `cargo test --workspace --features cutroom-server/postgres --locked`, `npx vitest run` in `frontend/` and `cutroom-mcp/`, `engine/prepare_test.sh`, `docker/entrypoint_test.sh`, `tests/shell/test_*.sh` | nothing running, no network |
| postgres | `scripts/test/postgres.sh`: the store and the tool keys on a real PostgreSQL server ([below](#postgresql-tests)) | Docker |
| e2e | Playwright in `frontend/e2e/`, run by `scripts/e2e.sh` on its own stack ([how](development.md#end-to-end-tests)) | Docker, `engine/prepare.sh` run once, `npm install` in `frontend/` |
| perf | the editor's perf run in `frontend/e2e/perf/`, by hand ([below](#perf-run)) | a running stack, a production build, Playwright's Chromium, ffmpeg |
| release | `scripts/test/round.sh --expect-head <sha>`: [the release round](#release-round) | Docker, Trivy, `engine/prepare.sh` run once, `.venv`, ports 5694, 5674 and 6673 |

## Release round

`scripts/test/round.sh` runs these steps in order on one pinned commit ([releasing](releasing.md)). Together they are the
`release` tier; of the other tiers, `unit` runs inside `precommit` (after `install` has put the npm packages in fresh), and `postgres` and `e2e` in the steps of those names.

| Tier | Runs |
| --- | --- |
| install | `npm ci` in `frontend/` and `cutroom-mcp/`, so that the next step runs their checks and tests on a fresh install; the image build does their production build |
| precommit | both hook stages on every file: format, lint, the guards, type checks, the unit tier, `cargo deny`, docs-vs-code |
| postgres | `scripts/test/postgres.sh` |
| docs | `npm ci`, typecheck and build in `docs-site/` |
| images | `scripts/build-push.sh --no-push --no-latest`: only the commit tag (build, contents check, Trivy gate), then a Trivy configuration scan of the tree, a Trivy scan of the pinned `postgres` image, and a Grype report that never fails the tier |
| stack | `./opencutroom.sh start` and `./opencutroom.sh health` on its own instance (port 5694) from that tag, on SQLite, as an updated older install is; a running instance and its image tags are left alone |
| e2e | `scripts/e2e.sh`, on its own stack from the built image (port 5674), on PostgreSQL |
| fresh | `scripts/test/fresh_install.sh`: the one-line installer in a new folder on port 6673, with and without the GPU, an update from inside the folder, a plain `docker compose`, then health, sign-in, backup, restore (on PostgreSQL, with a setting changed in between) and purge |
| desktop | `scripts/build_desktop.sh` (the Linux packages); only with `ROUND_DESKTOP=1` |

## Shell tests

`tests/shell/` tests `opencutroom.sh`, `setup-opencutroom.sh`, `scripts/common.sh` and `scripts/build-push.sh` on a copy of the project, with a fake `docker` that records its calls, and checks that every version file agrees with `VERSION`. No Docker and no network:

```bash
for t in tests/shell/test_*.sh; do "$t"; done
```

## PostgreSQL tests

```bash
scripts/test/postgres.sh
```

It starts a throwaway PostgreSQL on a free loopback port with its data in memory, runs the tests that need one and removes it. They are the same behaviour tests that `cargo test` runs on SQLite, the plan of each query on filled tables, the migrations, the lock that keeps a second server off a database, and the move of an install from its SQLite files (`cutroom database move`). Each test has a database of its own. They are behind the Cargo feature `postgres-tests`, so a plain `cargo test` neither runs nor skips them; without a server they fail.

## Browser tests

`scripts/e2e.sh` runs them on a throwaway stack ([how](development.md#end-to-end-tests)):

- The browser runs in Playwright's own image, with `ffprobe` added, and shares the app container's network. On the host, Chromium fails the requests in flight with `ERR_NETWORK_CHANGED` whenever a network interface comes or goes, which happens each time any container starts or stops.
- The engine runs with `SCARLET_BACKGROUND_PREP=0`, so it makes no proxies and reads no pictures ahead. What a test sees is what the page asked for.
- A whole run of `scripts/e2e.sh` does four tests at once, against one app. A test that changes the app's settings (a
  fake Hearth, mask service or library) or opens the list of every project is tagged `@alone`
  (`test('…', { tag: '@alone' }, …)`): those run after the others, one at a time.
- Nothing is retried. A test that passes only sometimes has a cause to find; its trace is in `.claude/tmp/e2e/results/`.

To run them against your own
stack, put the files of `frontend/e2e/fixtures/` in its media folder and give the tests its password
(`CUTROOM_PASSWORD` in `.env`) as `E2E_PASSWORD`:

```bash
./opencutroom.sh start
cd frontend && BASE_URL=http://localhost:5673 E2E_PASSWORD=... E2E_CHANNEL=chrome npx playwright test
```

`E2E_CHANNEL=chrome` uses an installed Chrome; without it, Playwright's Chromium is used (`npx playwright install chromium`). With `ffprobe` installed, the export test also measures the length of the MP4 it downloads.

The AI tests (`live-assistant*.spec.ts`) run only with `E2E_ASSISTANT=1` on that command. Each request in them is a paid run of the cheapest model on offer, and the ones that go by what is said also need `E2E_TRANSCRIPT=1`. They need an Anthropic API key: add `docker-compose.test.yml` to `COMPOSE_FILE` and put the key in `.env` as `ANTHROPIC_API_KEY` (see [compose files](../configuration/compose-files.md)). The generation tests run only with `E2E_HEARTH=1`, on a stack with Hearth set up.

## Perf run

How smooth the editor is, scenario by scenario: opening a project, zooming, scrolling, scrubbing, dragging and trimming, blading, undo, typing in the inspector, the shuttle, the media bin and the waveforms. For each it prints the main thread's time, long tasks, frame times, the slowest input to the next paint, the requests made and the heap. It measures a production build, never the dev server:

```bash
cd frontend
npx vite build && npx vite preview --port 5188 --strictPort    # proxies to cutroom on :5673
BASE_URL=http://127.0.0.1:5188 E2E_PASSWORD=... npx playwright test -c e2e/perf/playwright.perf.config.ts
```

The first run makes 40 short synthetic clips with ffmpeg (into `PERF_MEDIA_DIR`), uploads them to a new project, lays them out on two picture and two sound tracks over two minutes, and deletes the project at the end. `PERF_KEEP=1` keeps it and `PERF_PROJECT=<id>` reuses it; `PERF_ONLY=<pattern>` runs only the scenarios it matches, one at a time on a shared machine; `PERF_FILES`, `PERF_TRACKS` and `PERF_SECONDS` make the project bigger. Every scenario that edits puts the cut back before the next.

## Hooks

```bash
.venv/bin/pre-commit run --all-files
.venv/bin/pre-commit run --all-files --hook-stage pre-push
```

The commit stage runs format, lint, the guards, the shell tests and `docker compose config` on every overlay and the sets that go together (`scripts/compose_config.sh`); the push stage adds the type checks, the unit suites, `cargo deny` and the docs-vs-code check. CI runs both on every pull request, then `scripts/test/postgres.sh`.

A new test is seen to fail before the fix. A failing test is fixed at its cause, never skipped or loosened: the skip guard only lets the number of skipped tests fall.
