# Release plan: v0.1.0, like OpenAudio and OpenSpeakers

**Status (2026-12-28):** done: v0.1.0 was released on 2026-12-23. A record.

Written 2026-12-23 for a fresh agent. Goal: OpenCutRoom ready for its first release (`v0.1.0`, plan §7 phase 5,
`docs/design/00_plan.md:380-386`), with the release machinery OpenAudio (`../OpenAudio`, v0.2.0) and
OpenSpeakers (`../open_speakers`, v0.3.0) use. Commands, setup, overlays and docs-site shape already match
them (`03_repo_parity_plan.md`, merged in `787a9de`). This plan covers what a **release** still needs. It stops
before tag and push.

Sources: `~/.claude/skills/release-round/SKILL.md` (+ `round.sh`), `~/.claude/skills/universal-release/SKILL.md`,
`~/.claude/skills/supply-chain-gate/SKILL.md`, `~/.claude/skills/tauri-desktop/templates/release-checklist.md`,
`../claude-setup/standards/{07-release-round,08-supply-chain,10-installers,18-tauri-desktop}.md`.

## 0. Preconditions (check first)

- Open worktrees on 2026-12-23: `.claude/worktrees/{cues,gate-C,perf-engine,perf-frontend,transcript-queue}`. These
  lanes merge (or are abandoned) before G0; the release head contains no lane still in flight.
- Disk: the data disk is at 91 %, 165 GB free (`df -h .`). Standard: cleanup at once past 85 %, no new builds
  under 150 GB. Before G0: remove merged worktrees and branches, `.claude/tmp/cargo-target/*` of merged lanes
  (`.claude/tmp` holds 12 GB), the repo-root `target/` (1 GB, ignored). The image tier needs about 30 GB, the desktop
  build about 15 GB.
- Tools present on the Linux build host: `trivy`, `grype`, `gh`, `docker`, `cargo-deny`, `hadolint`, `shellcheck`. **Missing:
  `shfmt`** (hooks use it; install it into the project's tooling, not ad hoc, or confirm the hook ships its own).
  `gitleaks` comes from pre-commit (`.pre-commit-config.yaml:36-46`).
- No git remote (`git remote -v` is empty). Publishing waits for owner decision D4.

## 1. Gap table

| # | Item | Sibling evidence | OpenCutRoom state | Action |
| --- | --- | --- | --- | --- |
| 1 | Version file | `OpenAudio/VERSION` (`0.2.0`), `open_speakers/VERSION` (`v0.3.0`) | `VERSION` `0.0.1` | bump to `0.1.0` at release (§3, step V) |
| 2 | Version kept equal across files | `open_speakers/backend/tests/test_version.py`; `OpenAudio/setup-openaudio.sh:7-12` + `tests/shell/test_setup.sh` | equal by hand: `Cargo.toml:6`, `apps/desktop/src-tauri/Cargo.toml:5`, `frontend/package.json:4`, `cutroom-mcp/package.json:4`, `docs-site/package.json:3`; only the desktop script checks one (`scripts/build_desktop.sh:61-62`) | lane L1: `tests/shell/test_version.sh` + hook |
| 3 | CHANGELOG compare links | `OpenAudio/CHANGELOG.md` tail (`[Unreleased]: …compare/v0.2.0...HEAD`) | `CHANGELOG.md`: `[Unreleased]` only, no link refs | lane L4 adds the refs; step V moves entries under `[0.1.0]` |
| 4 | Round script | `OpenAudio/scripts/test/round.sh` (210 lines), `open_speakers/scripts/test/round.sh` | missing (`scripts/test/` absent) | lane L1 |
| 5 | Fresh-install test | `OpenAudio/scripts/test/fresh_install.sh`, `open_speakers/scripts/test/fresh_install.sh` | missing | lane L1 |
| 6 | Build, scan, push script | `OpenAudio/scripts/build-push.sh` (`--no-push`, `--only`, `--version=`), `open_speakers/scripts/docker_push.sh` | missing; `image.yml` builds `opencutroom:ci` and gates it, no push | lane L1: `scripts/build-push.sh` |
| 7 | Built-image contents check | `open_speakers/scripts/release/check_image_contents.sh` (standard 08 "Runtime image contents") | missing; only `.dockerignore` | lane L1, adapted to Node + Rust (no `pip list`) |
| 8 | Trivy gate | `OpenAudio/scripts/release/trivy_gate.sh` + allowlist | present: `scripts/release/trivy_gate.sh`, empty `trivy-allowlist.txt`, `.github/workflows/image.yml` | keep; prove it fails once (supply-chain-gate step 3) in G0 if never done |
| 9 | Digest-pinned bases | siblings' Dockerfiles | every external `FROM` pinned (`Dockerfile:9,67,71,103`); `USER 1000` (`Dockerfile:121`) | keep; Go tool `scarlet-net` is desktop only (NOTICE:56), so no image Go-stdlib issue |
| 10 | Image name, tag | `davidamacey/openaudio-<name>` (`OpenAudio/scripts/build-push.sh:15`) | `davidamacey/opencutroom:${VERSION:-dev}` (`docker-compose.yml:8`), `docker-compose.prod.yml` | keep; `build-push.sh` tags `:<VERSION>` and `:latest` |
| 11 | Management script `push` | `OpenAudio/openaudio.sh:208` (`push) exec scripts/build-push.sh`) | `opencutroom.sh` has no `push` (left out on purpose, `03_repo_parity_plan.md` §2.1) | lane L1 adds `push` now that the script exists |
| 12 | One-line installer | `OpenAudio/setup-openaudio.sh:7-13` (`RAW_BASE` at the tag, `STANDALONE_FILES`) | none; setup needs a clone, `--build` default (`03_repo_parity_plan.md` §3 defers it to the first release) | lane L2 |
| 13 | Published image the default | `OpenAudio/setup-openaudio.sh:31` (new `.env` gets published images) | `setup-opencutroom.sh` defaults to build for a new `.env` | lane L2: `--prod` default for a new `.env`; `--build` stays |
| 14 | `.env.example` complete | siblings' env-audit | `config-gaps` merge `dae03e2`; docs-vs-code hook checks `CUTROOM_*` | G0: run the `env-audit` skill read-only; reds to L2 |
| 15 | Docs: releasing page | `open_speakers/docs-site/docs/developer-guide/releasing.md` (84 lines: round, version, tag+images, GitHub release, check published) | `docs-site/docs/developer-guide/releasing.md` (13 lines, "no release yet") | lane L4 rewrites in OpenSpeakers' five sections |
| 16 | Docs: install, upgrade, desktop | OpenAudio `installation/install.md`, `operations/update.md` | present: `installation/{install,desktop}.md`, `operations/update.md` | L2 updates install + quick-start (one-liner); L3 desktop.md (checksums, signing state) |
| 17 | Docs deploy | `OpenAudio/.github/workflows/docs.yml` | `.github/workflows/docs.yml` deploys Pages on `main`; `docs-site/site.config.ts:18,29-30` | owner: enable Pages after D4 |
| 18 | README | `OpenAudio/README.md` (incl. `## Screenshots`) | `README.md` sections match except no Screenshots, no Desktop section | L4: add a Desktop section (link `apps/desktop/README.md`); Screenshots after owner drives the app (optional) |
| 19 | SECURITY, CONTRIBUTING, CoC, templates | `open_speakers/{SECURITY,CONTRIBUTING}.md`, `.github/ISSUE_TEMPLATE/*.md`, `PULL_REQUEST_TEMPLATE.md`, `CODEOWNERS` | all present: `SECURITY.md` (Supported versions at :40), `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `.github/ISSUE_TEMPLATE/*.yml`, `.github/pull_request_template.md`, `CODEOWNERS` | L4: `SECURITY.md` Supported versions names `0.1.x` |
| 20 | CI both hook stages | `OpenAudio/.github/workflows/ci.yml:57-60` | `.github/workflows/ci.yml` runs both stages on all files | keep |
| 21 | Release workflow | none in either sibling (`.github/workflows`: ci, docs, docs-links) | none | none: scripts publish, as siblings do |
| 22 | Licence and notice | siblings: `LICENSE` | `LICENSE` (AGPL-3.0-or-later), `NOTICE`, `scripts/licenses/third_party.sh` + `deny.toml`, `/licenses`, About (merge `dec6bfb`); `tests/shell/test_licenses.sh` | keep; G0 checks the built image has `/app/licenses` (L1 contents check) |
| 23 | Desktop packages | none in siblings | `scripts/build_desktop.sh` (deb, AppImage, app, dmg; notarises + staples the dmg, `:252-262`), `scripts/build_desktop.ps1` (NSIS, reports signature, `:287`) | L3: `SHA256SUMS` in `apps/desktop/dist/`, release checklist ledger; signing per D9/D10 |
| 24 | Upgrade from last release | `OpenAudio/scripts/test/round.sh` stack tier, standard 10 | no prior release | N/A for v0.1.0; L1 keeps a v0.1.0 data folder snapshot recipe for v0.2.0's `acceptance-upgrade` |
| 25 | Scrub before public | standard: no LAN IPs, personal paths | `docs/design/00_plan.md` (4 absolute mount paths: :182,:201,:308,:344; build host names: :17,:235,:236,:382), `docs/design/02_build_plan.md` (8 absolute checkout paths: :80,:88,:98,:163,:232,:285,:286,:357; a host name :8), `docs/design/01_spikes.md:85`; `crates/cutroom-engine/src/providers/config.rs:585` (a home-LAN-style address in a test of `is_local_address`); history: 4 added lines with a NAS path or a LAN address | L4 scrubs the tree; history per D12 |
| 26 | Repo URL in files | — | `github.com/davidamacey/OpenCutRoom` in 18 files (`git grep -l`), incl. `Dockerfile:98`, `NOTICE:10`, `docs-site/site.config.ts:18`, `frontend/src/lib/components/settings/about.test.ts` | after D4, one sweep if the owner/org differs (OpenSpeakers is under `attevon-llc`, `open_speakers/docs-site/site.config.ts:18`) |
| 27 | Tiers for the round | `OpenAudio/scripts/test/round.sh:24-36` | `scripts/guards/tiers.toml`: `unit`, `e2e` only | L1: round tier names map to these two plus non-test steps (hooks, images, stack, fresh, desktop) |

## 2. Lane cards

Use the `lane-waves` skill. One wave, four lanes, Sonnet each, worktrees under `.claude/worktrees/<lane>`. Light checks
only in lanes: `shellcheck`, `bash -n`, the shell tests they add, `.venv/bin/pre-commit run --files <touched>`. No
Docker, no image builds, no `--all-files`, no desktop builds. Files are disjoint across lanes.

### L1 `release-tooling`

**Files:** `scripts/test/round.sh` (new), `scripts/test/fresh_install.sh` (new), `scripts/build-push.sh` (new),
`scripts/release/check_image_contents.sh` (new), `opencutroom.sh`, `tests/shell/test_opencutroom.sh`,
`tests/shell/test_build_push.sh` (new), `tests/shell/test_version.sh` (new), `scripts/guards/tiers.toml`,
`.pre-commit-config.yaml`, `.github/workflows/image.yml`.

**Steps:**

1. `scripts/build-push.sh`: copy `OpenAudio/scripts/build-push.sh`; one image `app`: `docker build --target runtime
   --tag davidamacey/opencutroom:$version --tag davidamacey/opencutroom:latest .`, then
   `scripts/release/check_image_contents.sh` and `scripts/release/trivy_gate.sh image`; `--no-push`, `--version=`,
   `--help`; repository from `CUTROOM_REPOSITORY` (default `davidamacey`). Pushes nothing unless both checks pass.
   Source `scripts/common.sh` (`die`, `log_*`, `require_docker`).
2. `scripts/release/check_image_contents.sh`: adapt `open_speakers/scripts/release/check_image_contents.sh`. Fail on
   `tests/`, `docs/`, `docs-site/`, `.git`, `.env*` (not `.env.example`), `frontend/src`, `frontend/e2e`,
   `*.test.ts`, `Dockerfile*`, `playwright*`, `vitest*` outside `node_modules` of installed packages, a root `USER`;
   require `/app/licenses/LICENSE` and `/app/licenses/NOTICE` (the licence lane's paths; check `Dockerfile:85-103`
   for the exact folder). Exit 0/1/2 as the original.
3. `opencutroom.sh`: `push) exec scripts/build-push.sh "$@" ;;` and a help line; `tests/shell/test_opencutroom.sh`
   asserts the dispatch with the fake `docker` of `tests/shell/lib.sh`.
4. `tests/shell/test_version.sh`: `VERSION` equals the `version` in `Cargo.toml` `[workspace.package]`,
   `apps/desktop/src-tauri/Cargo.toml`, `frontend/package.json`, `cutroom-mcp/package.json`, `docs-site/package.json`
   and the top of each `package-lock.json` beside them, and `Cargo.lock`/`apps/desktop/src-tauri/Cargo.lock` entries
   for `cutroom-*`/the desktop crate. Seen red first (edit one copy in a scratch project copy). Add a pre-commit hook
   (`files:` those paths) and list it under `[tier.unit]` `runs` and `paths` in `tiers.toml`.
5. `tests/shell/test_build_push.sh`: fake `docker` and `trivy` on `PATH`: `--no-push` never calls `docker push`; a
   failing gate stops before push; `--version=` sets both tags.
6. `scripts/test/round.sh`: copy `~/.claude/skills/release-round/round.sh` in OpenAudio's shape
   (`OpenAudio/scripts/test/round.sh`). Tiers and `ORDER`:
   - `precommit`: `.venv/bin/pre-commit run --all-files && .venv/bin/pre-commit run --all-files --hook-stage pre-push`
     (covers fmt, clippy, `cargo doc` with `-Dwarnings`, `cargo test`, `cargo deny`, vitest, svelte-check, shell
     tests, docs-vs-code, gitleaks history)
   - `frontend`: `cd frontend && npm ci && npm run check && npm test && npm run build`; same for `cutroom-mcp`
   - `docs`: `cd docs-site && npm ci && npm run typecheck && npm run build`
   - `images`: `scripts/build-push.sh --no-push --version="$ROUND_TAG"` then tag `:<VERSION>` and `:latest`
     (`<VERSION>-g<sha12>`, `-dirty` on a changed tree, as `OpenAudio/scripts/test/round.sh:73-78`); then
     `trivy_gate.sh config .` and `grype davidamacey/opencutroom:$ROUND_TAG` as a report (never fails the tier)
   - `stack`: `./opencutroom.sh start && ./opencutroom.sh health`
   - `e2e`: `scripts/e2e.sh` (its own throwaway stack, port `E2E_PORT`)
   - `fresh`: `scripts/test/fresh_install.sh`
   - `desktop`: `scripts/build_desktop.sh` (Linux deb + AppImage only; off unless `ROUND_DESKTOP=1`)
   - `NEEDS_IMAGES=(stack e2e fresh)`; `REQUIRED_TOOLS=(git bash docker npm trivy curl cargo)`; `MIN_FREE_GB=60`.
   Verdict file as OpenAudio's. Never tags or pushes.
7. `scripts/test/fresh_install.sh`: after `OpenAudio/scripts/test/fresh_install.sh`. The one-line installer
   (`setup-opencutroom.sh` fed on stdin, `OPENCUTROOM_RAW_BASE=file://<repo>` — contract with L2) in
   `.claude/tmp/fresh/` with its own `COMPOSE_PROJECT_NAME`, port `6673`, its own data and media folders; `--yes`;
   start; `health`; `GET /` 200; sign in with the generated password read from the instance's `.env` (never printed);
   `GET /api/…/health` or the route `opencutroom.sh health` uses; `backup`, `restore`, `purge`. Once with
   `docker-compose.gpu.yml`, once without (`FRESH_MODES="gpu nogpu"`). `FRESH_PUBLISHED=1` fetches from GitHub at the
   tag instead (after the release). `FRESH_KEEP=1` as OpenAudio's.
8. `.github/workflows/image.yml`: replace the build-push-action + gate steps with `scripts/build-push.sh --no-push
   --version=ci` only if it keeps the GHA cache; otherwise add one step
   `scripts/release/check_image_contents.sh "$IMAGE"` after the build. Keep action SHAs pinned.
9. `tiers.toml`: no new test tiers needed beyond step 4 (round tiers that are not test files are not tiers there);
   the header comment of `round.sh` names the mapping.

**Checks:** `shellcheck` on every new script; `tests/shell/test_*.sh` green, each new test seen red once;
`bash scripts/test/round.sh --preflight`; `.venv/bin/pre-commit run --files <touched>`.

### L2 `installer`

**Files:** `setup-opencutroom.sh`, `tests/shell/test_setup.sh`, `scripts/common.sh` (only if a helper is needed),
`README.md` (`## Install` and `## Update` only), `docs-site/docs/installation/install.md`,
`docs-site/docs/getting-started/quick-start.md`, `docs-site/docs/operations/update.md`, `.env.example`.

**Steps:**

1. Top of `setup-opencutroom.sh`, as `OpenAudio/setup-openaudio.sh:7-13`: `OPENCUTROOM_VERSION="0.0.1"` (kept equal
   to `VERSION` by `tests/shell/test_setup.sh`), `RAW_BASE="${OPENCUTROOM_RAW_BASE:-https://raw.githubusercontent.com/
   davidamacey/OpenCutRoom/v$OPENCUTROOM_VERSION}"`, `STANDALONE_FILES=(docker-compose.yml docker-compose.prod.yml
   docker-compose.gpu.yml docker-compose.suite.yml docker-compose.audio.yml docker-compose.openwebui.yml .env.example
   opencutroom.sh scripts/common.sh VERSION docker/<whatever the compose files mount: check docker-compose.yml>)`.
   Run from stdin (no clone): fetch them into `./opencutroom/` (or `$OPENCUTROOM_DIR`), then continue as from a clone.
2. Mode: a new `.env` gets `--prod` (published image) by default; a clone that has no published image for its
   `VERSION` can pass `--build`. `--dev` unchanged.
3. Test: `test_setup.sh` cases for stdin mode with `OPENCUTROOM_RAW_BASE=file://$project`, every `STANDALONE_FILES`
   entry present after, the version constant equal to `VERSION`, the new-`.env` default mode is prod. Seen red first.
4. Process budget (standard 10): count external processes in one `--yes --env-only` run with a counting wrapper in the
   test and pin a ceiling.
5. README `## Install`: the one-liner (`curl -fsSL …/v<VERSION>/setup-opencutroom.sh | bash`) above the clone path;
   `## Update`: `./opencutroom.sh update` pulls the published image. Same text in `install.md`, `quick-start.md`,
   `update.md`.
6. Run the `env-audit` skill read-only on `.env.example` against `crates/*/src` and the compose files; fix gaps.
7. Note in the script header: the one-liner works only once the tag and the image are published (D4).

**Checks:** `shellcheck`; `tests/shell/test_setup.sh` green; `.venv/bin/pre-commit run --files <touched>`
(docs-vs-code at `--hook-stage pre-push` on the docs pages touched).

### L3 `desktop-release`

**Files:** `scripts/build_desktop.sh`, `scripts/build_desktop.ps1`, `apps/desktop/README.md`,
`docs-site/docs/installation/desktop.md`, `docs/release/desktop_checklist.md` (new).

**Steps:**

1. Both scripts: after collecting into `apps/desktop/dist/`, write `SHA256SUMS` (`sha256sum` on Linux, `shasum -a
   256` on macOS, `Get-FileHash` on Windows, same `<hash>  <name>` format), one per OS build, named
   `SHA256SUMS-<os>-<arch>.txt` so three builders do not overwrite each other.
2. macOS: signing preflight before the long build when `APPLE_SIGNING_IDENTITY` is set: sign a throwaway binary
   (`codesign -s "$APPLE_SIGNING_IDENTITY" --options runtime`) and `xcrun notarytool history` with the given
   credentials; fail early with the keychain message (standard 18 §2 macOS, `errSecInternalComponent`). After
   stapling, run `codesign --verify --deep --strict` and `spctl -a -vv -t install` on the dmg.
3. Windows: optional `-SignCommand`/`CUTROOM_WINDOWS_SIGN_COMMAND` passed to `bundle.windows.signCommand` through a
   config overlay at build time (<https://v2.tauri.app/distribute/sign/windows/>); without it, unchanged (unsigned,
   README explains SmartScreen).
4. `docs/release/desktop_checklist.md`: copy `~/.claude/skills/tauri-desktop/templates/release-checklist.md`, drop
   rpm, fill OpenCutRoom's paths (identifier `org.opencutroom.desktop`, `apps/desktop/src-tauri/tauri.*.conf.json`,
   the Final Cut handoff round trip from the Mac, `00_plan.md:384`).
5. `apps/desktop/README.md` and `desktop.md`: checksums, how to verify them, the signing state per OS for v0.1.0.

**Checks:** `shellcheck scripts/build_desktop.sh`; PowerShell parse check only if `pwsh` exists (else leave for C6 on
the Windows machine); pre-commit on touched files. No build.

### L4 `release-docs-scrub`

**Files:** `CHANGELOG.md`, `SECURITY.md`, `README.md` (new `## Desktop app` section and `## Licence` only; L2 owns
Install/Update — coordinator merges L2 first), `docs-site/docs/developer-guide/releasing.md`,
`docs-site/docs/developer-guide/testing.md`, `docs/design/00_plan.md`, `docs/design/01_spikes.md`,
`docs/design/02_build_plan.md`, `docs/design/README.md`, `crates/cutroom-engine/src/providers/config.rs` (one line).

**Steps:**

1. `releasing.md`: OpenSpeakers' five sections (`open_speakers/docs-site/docs/developer-guide/releasing.md`) with
   our commands: round (`scripts/test/round.sh` options and tiers from L1 card step 6), version and changelog (the
   files of L1 step 4), tag and image (`git tag -a v0.1.0`, `./opencutroom.sh push`), desktop packages
   (`scripts/build_desktop.sh` on Linux and the Mac, `scripts/build_desktop.ps1` on Windows, attach with
   `SHA256SUMS-*`), the GitHub release last, then `FRESH_PUBLISHED=1 scripts/test/fresh_install.sh`. Keep the FFmpeg
   source-offer step (current item 7).
2. `testing.md`: add the round tiers table.
3. `CHANGELOG.md`: add `[Unreleased]: https://github.com/davidamacey/OpenCutRoom/commits/main` (no tag to compare yet);
   step V replaces it.
4. `SECURITY.md` `## Supported versions`: `0.1.x` supported, earlier none.
5. Scrub (gap 25): replace absolute checkout paths with "a sibling checkout `../<x>`" and the NAS data folder
   with "a NAS folder such as `<nas>/opencutroom/`"; replace build host names with "the
   Linux build host", "a Mac". Keep meaning; these are design records. `config.rs:585`: keep a private-range literal
   but use `10.0.0.20` unless the owner confirms the old address is not their LAN.
6. Verify: `git grep -n -I -E '/mnt/(nvm|nas)|/home/[a-z]+|192\.168\.[0-9]+\.|<host names>'`
   returns nothing outside lock files. `CLAUDE.md` is committed (siblings commit theirs too:
   `git -C ../OpenAudio ls-files CLAUDE.md`); scrub it by the same rule (it names `.claude/work/` and sibling checkouts
   only, keep those).
7. `docs/design/README.md`: list `05_release_plan.md`.

**Checks:** pre-commit on touched files, then `--hook-stage pre-push` on them (docs-vs-code, cited paths);
`cargo test -p cutroom-engine providers::config` in the lane's `CARGO_TARGET_DIR`.

### Merge order

L2, then L1 (its fresh-install test uses L2's `OPENCUTROOM_RAW_BASE`), L3, L4. Remove each worktree and branch on
merge; `cargo clean` lane targets.

## 3. Release round for this repo

Pin: `HEAD=$(git rev-parse HEAD)`, tree clean, every lane merged. Results under `.claude/tmp/round-<time>/`. Heavy
steps run niced and in the background, one at a time (the host is shared):
`systemd-run --user --scope -p MemoryMax=64G -p CPUQuota=800% nice -n 19 <cmd>`.

### V. Version commit (before G0, so the round tests the release commit)

1. `VERSION` → `0.1.0`; `Cargo.toml` `[workspace.package] version`; `apps/desktop/src-tauri/Cargo.toml`;
   `frontend/`, `cutroom-mcp/`, `docs-site/` `package.json`; then `npm install --package-lock-only` in each of the
   three; `cargo update -w` and `cargo update -w --manifest-path apps/desktop/src-tauri/Cargo.toml`;
   `OPENCUTROOM_VERSION` in `setup-opencutroom.sh`.
2. `CHANGELOG.md`: `## [0.1.0] - <date>` under `[Unreleased]`; links
   `[Unreleased]: …/compare/v0.1.0...HEAD`, `[0.1.0]: …/releases/tag/v0.1.0`. Placeholders in MD049 emphasis style.
3. `tests/shell/test_version.sh` green. Commit `chore(release): 0.1.0`.

### G0 (on the pinned head)

```bash
scripts/test/round.sh --preflight --expect-head "$HEAD"
.venv/bin/pre-commit run --all-files
.venv/bin/pre-commit run --all-files --hook-stage pre-push      # includes cargo doc -Dwarnings, cargo test, cargo deny
env RUSTDOCFLAGS=-Dwarnings CARGO_TARGET_DIR=.claude/tmp/cargo-target/release \
  cargo doc --workspace --no-deps --locked                       # only if the hook was skipped for no Rust change
scripts/licenses/third_party.sh                                   # licence allowlist (deny.toml); tests/shell/test_licenses.sh
(cd docs-site && npm ci && npm run typecheck && npm run build)
scripts/build-push.sh --no-push --version="0.1.0-g${HEAD:0:12}"   # build, contents check, Trivy HIGH/CRITICAL gate
scripts/release/trivy_gate.sh config .
grype "davidamacey/opencutroom:0.1.0-g${HEAD:0:12}"               # report only
```

Also once, if not yet proved: `scripts/release/trivy_gate.sh fs <dir with a known vulnerable pin>` exits 1. No
database tier (SQLite, no migrations framework beyond the store's own; its tests are in `cargo test`). Reds go to one
lane each, merge, re-pin, repeat G0.

### R (full round, background, read the verdict when notified)

```bash
scripts/test/round.sh --expect-head "$HEAD" --out ".claude/tmp/round-R-${HEAD:0:12}"
# tiers: precommit frontend docs images stack e2e fresh   (+ desktop with ROUND_DESKTOP=1)
E2E_ASSISTANT=1 E2E_HEARTH=1 scripts/e2e.sh                     # live specs, only with D5 keys rotated or the test key
```

Then the owner drives the web app (Final Cut benchmark, `memory: fcp-benchmark`). Desktop builds in R, one per OS:

- Linux (the Linux build host): `ROUND_DESKTOP=1 scripts/test/round.sh --only desktop --expect-head "$HEAD"`.
- macOS (a Mac, from a terminal at it for a signed build): `git fetch && git checkout "$HEAD" &&
  scripts/build_desktop.sh`; checklist lines in `docs/release/desktop_checklist.md`.
- Windows (a Windows machine, PowerShell 5.1): `powershell -ExecutionPolicy Bypass -File scripts\build_desktop.ps1`.

A red is never retried into green; collect all reds.

### C1 (one fix round)

Fixes in lanes, merged; re-pin `HEAD`; rerun only touched tiers:
`scripts/test/round.sh --only <tiers> --expect-head "$HEAD" --out .claude/tmp/round-C1-<sha12>`.

### C6 (final)

On the last head: `scripts/test/round.sh --only images,stack,fresh --expect-head "$HEAD"`; desktop builds on all
three OSes from that head; every line of `docs/release/desktop_checklist.md` ticked with evidence; `SHA256SUMS-*`
collected. Upgrade from last release: N/A for v0.1.0 (no earlier release); save a v0.1.0 data folder
(`./opencutroom.sh backup`) as the fixture for v0.2.0's upgrade tier.

**Stop.** Report the head, the verdict path and what the owner should drive. No tag, no push, no `gh release`, no
`docker push`. After the owner's OK, `universal-release` (owner-invoked): tag `v0.1.0` annotated, push, `./opencutroom.sh
push`, attach desktop packages, `gh release create` last, `FRESH_PUBLISHED=1 scripts/test/fresh_install.sh`.

Cleanup at the end: `.claude/tmp/cargo-target/*`, `.claude/tmp/fresh`, round logs older than the verdict kept,
`apps/desktop/dist` after upload, desktop builders' build caches; report free disk.

## 4. Owner decisions

All decided by 0.1.1 (`00_plan.md` §10, decisions 10 to 13; D2, D4, D5 and D12 at 0.1.0). D9 and D10: unsigned for now.

| # | Decision | Evidence | Blocks |
| --- | --- | --- | --- |
| D1 | GPL FFmpeg static builds bundled in the macOS and Windows packages (written source offer, keep sources three years) | `NOTICE:58-63`, `scripts/licenses/ffmpeg.txt`, `releasing.md` item 7 | desktop release (mac, win) |
| D2 | Claude Code shipped inside the published image (`@anthropic-ai/claude-code@2.1.356`): its licence lets us redistribute it? | `Dockerfile:110` | image push |
| D3 | Redistribution of Scarlet's Uhm filler model (Desert Ant Labs Source-Available License 1.0) in desktop packages | `NOTICE:54-55`, `apps/desktop/src-tauri/build.rs:12` | desktop release |
| D4 | Public repo URL and owner (`davidamacey` vs `attevon-llc`, as OpenSpeakers); Docker Hub namespace; Pages | 18 files with the URL (gap 26); `open_speakers/docs-site/site.config.ts:18`; no git remote | push, installer, docs |
| D5 | Rotate the Haiku test key and the Hearth key before going public | `memory: test-api-key`; `docker-compose.test.yml` | going public |
| D6 | Does sign-out end the suite gate session too? | `crates/cutroom-server/src/auth.rs` | security docs, release notes |
| D7 | LTX-2 weights licence clause 20 before publishing generation features | `00_plan.md:418` (decision 9, open) | shipping generation in v0.1.0, or flag it off |
| D8 | OpenProcessor write access for ingest: personal key with `library.write` or a service-token scope | `00_plan.md:416` (decision 7, open) | library ingest docs |
| D9 | macOS: Developer ID + notarisation for v0.1.0, or ad hoc (testing only) | `apps/desktop/README.md` "Signing"; `00_plan.md:238` | mac package |
| D10 | Windows code signing (Azure Artifact Signing or a cert) or ship unsigned with the SmartScreen note | standard 18 §2 Windows; `scripts/build_desktop.ps1:287` | win package |
| D11 | Ship `scarlet-net` (Go, Tailscale tsnet) in the desktop app: it is not covered by the image Trivy gate; scan the staged binary with `trivy rootfs` or drop it | `NOTICE:56` | desktop release |
| D12 | Publish history as is (design docs held absolute mount paths and one line with a NAS path and a LAN address, 4 added lines; the commit author e-mail) or start the public repo from a scrubbed squash/rewrite | `git log -p -G '/mnt/\|192\.168'`; `git log --format=%ae` | going public |
| D13 | Version number: `0.1.0` as planned (`02_build_plan.md:71`), and which areas the release notes call preview (desktop, sandbox overlay off by default per `CHANGELOG.md`) | `CHANGELOG.md` `[Unreleased]` | step V |
| D14 | Chat model default for 0.1 (decision 8, "decided by G2") recorded as decided | `00_plan.md:417` | docs, release notes |
