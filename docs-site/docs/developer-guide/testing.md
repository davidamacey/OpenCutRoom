# Testing

Every test file belongs to a tier in `scripts/guards/tiers.toml`; a hook fails when one does not.

| Tier | Runs | Needs |
| --- | --- | --- |
| unit | `cargo test --workspace --locked`, `npx vitest run` in `frontend/` and `cutroom-mcp/`, `engine/prepare_test.sh`, `docker/entrypoint_test.sh`, `tests/shell/test_*.sh` | nothing running, no network |
| e2e | Playwright in `frontend/e2e/`, run by `scripts/e2e.sh` on its own stack ([how](development.md#end-to-end-tests)) | Docker, Playwright's Chromium |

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

## Hooks

```bash
.venv/bin/pre-commit run --all-files
.venv/bin/pre-commit run --all-files --hook-stage pre-push
```

The commit stage runs format, lint, the guards, the shell tests and `docker compose config` on every overlay; the push stage adds the type checks, the unit suites, `cargo deny` and the docs-vs-code check. CI runs both on every pull request.

A new test is seen to fail before the fix. A failing test is fixed at its cause, never skipped or loosened: the skip guard only lets the number of skipped tests fall.
