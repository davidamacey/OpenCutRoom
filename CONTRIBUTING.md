# Contributing to OpenCutRoom

Bug reports, ideas and fixes are welcome. OpenCutRoom is released under the [GNU Affero General Public License v3.0 or later](LICENSE).

## Licensing of contributions

By opening a pull request or sending a patch you agree that:

1. the contribution is your own work, or you have the right to submit it;
2. you license it under the same AGPL-3.0-or-later terms as the rest of the project.

Code copied from Scarlet keeps its MIT licence and notice ([NOTICE](NOTICE)).

## How to contribute

### Reporting bugs

- Search the [existing issues](https://github.com/davidamacey/OpenCutRoom/issues) first.
- Include the steps, what you expected, the logs (`./opencutroom.sh logs`), and your OS, Docker version and whether you use the web or the desktop app.
- Report a security problem as [SECURITY.md](SECURITY.md) describes, not in an issue.

### Suggesting features

Open an issue that describes what you want to do and why a regular video editor should do it. Open one first for anything large.

### Submitting a pull request

1. Branch from `main` and keep the pull request to one change.
2. Add tests with behaviour; a new test is seen to fail before the fix.
3. Update the documentation page of any behaviour, route, setting or command you change, in the same change.
4. Run the [checks](#checks) before you open it.

### Commit messages

[Conventional commits](https://www.conventionalcommits.org/): `type(scope): summary`, imperative mood. Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`, `security`.

- Merge with a merge commit; never squash. Each commit is a record.
- Never skip hooks or signing. Fix what a hook finds.

## Development setup

### Layout

| Path | What |
| --- | --- |
| `crates/` | Rust workspace; the binary is `cutroom` |
| `frontend/` | SvelteKit interface (Svelte 5 runes, TypeScript) |
| `cutroom-mcp/` | Scarlet's tool server plus OpenCutRoom's tools |
| `engine/` | the Scarlet pin, `prepare.sh`, patches, the check of copied files |
| `apps/desktop/` | the Tauri desktop app |
| `skills/` | OpenCutRoom's skills, shipped beside Scarlet's |
| `scripts/` | `common.sh` for the top-level scripts, the hook guards, release and desktop build scripts |
| `tests/shell/` | tests of `opencutroom.sh`, `setup-opencutroom.sh` and `scripts/common.sh` |
| `docs/design/` | the plan and design notes |
| `docs-site/` | the user documentation (Docusaurus) |

### Setup

You need Rust, Node 24 with npm, Docker, Python 3 (only to run the commit hooks), and `hadolint` and [`cargo-deny`](https://embarkstudios.github.io/cargo-deny/) on your `PATH`.

```bash
engine/prepare.sh                      # before npm: the packages link to the built engine
(cd frontend && npm ci)
(cd cutroom-mcp && npm ci)
python3 -m venv .venv
.venv/bin/pip install pre-commit ruff
.venv/bin/pre-commit install
./setup-opencutroom.sh --dev           # .env for development (debug logs, the page from frontend/build)
(cd frontend && npm run build)         # before the first start: the development overlay mounts frontend/build
```

### Checks

```bash
cargo test --workspace --features cutroom-server/postgres --locked
cargo clippy --workspace --all-targets --features cutroom-server/postgres,cutroom-tools/postgres-tests --locked -- -D warnings
scripts/test/postgres.sh               # the store on PostgreSQL; needs Docker
(cd frontend && npm run check && npm test)
(cd cutroom-mcp && npm run check && npm test)
for t in tests/shell/test_*.sh; do "$t"; done
.venv/bin/pre-commit run --all-files
.venv/bin/pre-commit run --all-files --hook-stage pre-push
```

Test tiers, including the browser tests that need a running app, are listed in `scripts/guards/tiers.toml`.

### Rules

- Scarlet is reused, not rewritten. Import its packages; copy only framework-free files, with the MIT notice and a header naming the source and tag. A change to the engine is a patch in `engine/patches/` with a reason.
- New server code is Rust. Do not add Python.
- No LAN addresses, passwords, tokens or personal paths in committed files.

## Code of Conduct

[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) applies to all project spaces.
