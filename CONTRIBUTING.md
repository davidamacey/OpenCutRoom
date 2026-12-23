# Contributing to OpenCutRoom

Bug reports and ideas are welcome as issues. Contributions are accepted under the [AGPL-3.0-or-later](LICENSE), the licence of this repo; open an issue first for anything large.

## Layout

| Path | What |
| --- | --- |
| `crates/` | Rust workspace; the binary is `cutroom` |
| `frontend/` | SvelteKit interface (Svelte 5 runes, TypeScript) |
| `cutroom-mcp/` | Scarlet's tool server plus OpenCutRoom's tools |
| `engine/` | the Scarlet pin, `prepare.sh`, patches, the check of copied files |
| `skills/` | OpenCutRoom's skills, shipped beside Scarlet's |
| `docs/design/` | the plan and design notes |
| `docs-site/` | the user documentation (Docusaurus) |

## Setup

You need Rust, Node 24 with npm, Docker, Python 3 (only to run the commit hooks), and `hadolint` and [`cargo-deny`](https://embarkstudios.github.io/cargo-deny/) on your `PATH`.

```bash
engine/prepare.sh                      # before npm: the packages link to the built engine
(cd frontend && npm ci)
(cd cutroom-mcp && npm ci)
python3 -m venv .venv
.venv/bin/pip install pre-commit ruff
.venv/bin/pre-commit install
```

## Checks

```bash
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
(cd frontend && npm run check && npm test)
(cd cutroom-mcp && npm run check && npm test)
.venv/bin/pre-commit run --all-files
.venv/bin/pre-commit run --all-files --hook-stage pre-push
```

Test tiers, including the browser tests that need a running app, are listed in `scripts/guards/tiers.toml`.

## Rules

- Scarlet is reused, not rewritten. Import its packages; copy only framework-free files, with the MIT notice and a header naming the source and tag. A change to the engine is a patch in `engine/patches/` with a reason.
- New server code is Rust. Do not add Python.
- Tests come with behaviour, and a new test is seen to fail before the fix.
- A change to behaviour, a route, a setting or a command updates the documentation in the same change.
- No LAN addresses, passwords, tokens or personal paths in committed files.

## Commits and pull requests

- [Conventional commits](https://www.conventionalcommits.org/): `type(scope): summary`, imperative mood. Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`, `security`.
- Merge with a merge commit; never squash. Each commit is a record.
- Never skip hooks or signing. Fix what a hook finds.
- Keep a pull request to one change.

## Security

Report vulnerabilities as [SECURITY.md](SECURITY.md) describes, not in an issue.
