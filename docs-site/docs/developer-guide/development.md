# Development

Layout, setup, checks and commit rules are in [CONTRIBUTING.md](https://github.com/davidamacey/OpenCutRoom/blob/main/CONTRIBUTING.md). Design documents are in [`docs/design/`](https://github.com/davidamacey/OpenCutRoom/tree/main/docs/design).

This site lives in `docs-site/`. See its `README.md` for the preview and build commands. A change to behaviour, a setting or a command updates its page in the same change.

## End-to-end tests

The Playwright specs in `frontend/e2e/` drive every user journey against a real stack: sign-in, projects, import, playback, editing, the trim tools, tracks and markers, the inspector, export, Settings and the layout. A test also fails on any console error or failed request that `frontend/e2e/allowlist.json` does not explain.

```bash
scripts/e2e.sh                       # everything that needs no model and no Hearth
scripts/e2e.sh trim.spec.ts          # one file; arguments go to `playwright test`
E2E_ASSISTANT=1 scripts/e2e.sh       # also the assistant, with the model key from .env
E2E_HEARTH=1 scripts/e2e.sh          # also generation, with the Hearth settings from .env
```

The script needs Docker, the frontend's `npm install`, Playwright's Chromium (`cd frontend && npx playwright install chromium`) and a host user with id 1000. It starts its own stack with a new password, an empty data folder and the clips in `frontend/e2e/fixtures/` as media, runs the tests, then stops the stack and deletes the data. The report is in `.claude/tmp/e2e/report/` and the stack's log in `.claude/tmp/e2e/stack.log`. With `ffprobe` installed, the export test also measures the length of the MP4 it downloads.

| Setting | Meaning |
| --- | --- |
| `E2E_PORT` | Host port of the test stack (default 5673). Set it while your own stack is running. |
| `E2E_IMAGE_VERSION` | Use the built image with this tag and skip the build. Without it the script builds the tag `e2e`. |
| `E2E_ASSISTANT`, `E2E_HEARTH` | `1` adds the specs that need a language model or Hearth, and the matching Compose file. |
| `E2E_ENV_FILE` | The env file those two read (default `.env`). Docker Compose reads it; the script does not. |
| `CUTROOM_SUITE_NETWORK` | The Docker network Hearth is on, for `E2E_HEARTH=1` (default `open-suite`). |
| `E2E_CHANNEL` | `chrome` uses an installed Chrome instead of Playwright's Chromium. |
