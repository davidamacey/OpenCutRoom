# Testing

Every test file belongs to a tier in `scripts/guards/tiers.toml`; a hook fails when one does not.

| Tier | Runs | Needs |
| --- | --- | --- |
| unit | `cargo test --workspace --locked`, `npx vitest run` in `frontend/` and `cutroom-mcp/`, `engine/prepare_test.sh`, `docker/entrypoint_test.sh`, `tests/shell/test_*.sh` | nothing running, no network |
| e2e | Playwright in `frontend/e2e/`, run by `scripts/e2e.sh` on its own stack ([how](development.md#end-to-end-tests)) | Docker, Playwright's Chromium |
| release | `scripts/test/round.sh --expect-head <sha>`: [the release round](#release-round) | Docker, Trivy, `engine/prepare.sh` run once, `.venv`, ports 5673, 5674 and 6673 |

## Release round

`scripts/test/round.sh` runs these steps in order on one pinned commit ([releasing](releasing.md)). Together they are the
`release` tier; of the other tiers, `unit` runs inside `precommit` and `frontend`, and `e2e` in the step of that name.

| Tier | Runs |
| --- | --- |
| precommit | both hook stages on every file: format, lint, the guards, type checks, the unit tier, `cargo deny`, docs-vs-code |
| frontend | `npm ci`, check, tests and build in `frontend/`; the same in `cutroom-mcp/` |
| docs | `npm ci`, typecheck and build in `docs-site/` |
| images | `scripts/build-push.sh --no-push` (build, contents check, Trivy gate), then a Trivy configuration scan of the tree and a Grype report that never fails the tier |
| stack | `./opencutroom.sh start` and `./opencutroom.sh health` |
| e2e | `scripts/e2e.sh`, on its own stack from the built image (port 5674) |
| fresh | `scripts/test/fresh_install.sh`: the one-line installer in a new folder on port 6673, with and without the GPU, then health, sign-in, backup, restore and purge |
| desktop | `scripts/build_desktop.sh` (the Linux packages); only with `ROUND_DESKTOP=1` |

## Shell tests

`tests/shell/` tests `opencutroom.sh`, `setup-opencutroom.sh`, `scripts/common.sh` and `scripts/build-push.sh` on a copy of the project, with a fake `docker` that records its calls, and checks that every version file agrees with `VERSION`. No Docker and no network:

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
