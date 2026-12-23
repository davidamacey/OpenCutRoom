# Testing

Every test file belongs to a tier in `scripts/guards/tiers.toml`; a hook fails when one does not.

| Tier | Runs | Needs |
| --- | --- | --- |
| unit | `cargo test --workspace --locked`, `npx vitest run` in `frontend/` and `cutroom-mcp/`, `engine/prepare_test.sh`, `docker/entrypoint_test.sh`, `tests/shell/test_*.sh` | nothing running, no network |
| e2e | Playwright in `frontend/e2e/`, run by `scripts/e2e.sh` on its own stack ([how](development.md#end-to-end-tests)) | Docker, Playwright's Chromium |
| perf | the editor's perf run in `frontend/e2e/perf/`, by hand ([below](#perf-run)) | a running stack, a production build, Playwright's Chromium, ffmpeg |

## Shell tests

`tests/shell/` tests `opencutroom.sh`, `setup-opencutroom.sh` and `scripts/common.sh` on a copy of the project, with a fake `docker` that records its calls. No Docker and no network:

```bash
for t in tests/shell/test_*.sh; do "$t"; done
```

## Browser tests

```bash
./opencutroom.sh start
cd frontend && BASE_URL=http://localhost:5673 E2E_CHANNEL=chrome npx playwright test
```

The AI tests need an Anthropic API key: add `docker-compose.test.yml` to `COMPOSE_FILE` and put the key in `.env` as `ANTHROPIC_API_KEY` (see [compose files](../configuration/compose-files.md)).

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

The commit stage runs format, lint, the guards, the shell tests and `docker compose config` on every overlay; the push stage adds the type checks, the unit suites, `cargo deny` and the docs-vs-code check. CI runs both on every pull request.

A new test is seen to fail before the fix. A failing test is fixed at its cause, never skipped or loosened: the skip guard only lets the number of skipped tests fall.
