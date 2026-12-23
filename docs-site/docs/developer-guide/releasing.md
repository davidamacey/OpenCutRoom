---
description: The release round, then the version, the tag and image, the desktop packages and the GitHub release.
---

# Releasing

There is no release yet. A release is one commit that passed the release round, then these steps in this order, as for
the sibling apps. The round never tags or pushes; nothing is published until it passes.

## 1. The release round

`scripts/test/round.sh` runs the test tiers, the image gate and a fresh install on one pinned commit, and writes
`status.tsv` and `verdict.txt` (which names the commit) to `.claude/tmp/round-<time>/`.

```bash
scripts/test/round.sh --expect-head "$(git rev-parse HEAD)"
```

| Option | Meaning |
| --- | --- |
| `--preflight` | Check tools, disk and the tree only. |
| `--only t1,t2` | Run only these tiers (a fix round reruns the tiers its fixes touched). |
| `--expect-head SHA` | Fail unless `HEAD` is that commit and the tree is clean. |
| `--out DIR` | Where to write `status.tsv`, the logs and `verdict.txt`. |

The tiers run in this order: precommit, frontend, docs, images, stack, e2e, fresh and, with `ROUND_DESKTOP=1`,
desktop. [Testing](testing.md#release-round) says what each runs.

A tier that runs the image (stack, e2e, fresh) is blocked, not run, unless the image was built from the commit under
test. A red tier is not retried until it passes: fix the cause and rerun it with `--only`.

The **stack** tier restarts the running instance on the new image. The **e2e** tier starts its own throwaway stack
from that image on port 5674; `E2E_PORT` picks another.

The round needs Docker, Trivy, Node with npm, Cargo, `.venv`, `engine/prepare.sh` run once, ports 5674 and 6673 free
and about 60 GB of free disk. Run it as user 1000, the container's user.

## 2. Version and changelog

In one `chore(release): X.Y.Z` commit, put `X.Y.Z` in:

- `VERSION`
- `Cargo.toml` (`[workspace.package]`) and `apps/desktop/src-tauri/Cargo.toml`
- `package.json` in `frontend/`, `cutroom-mcp/` and `docs-site/`
- `OPENCUTROOM_VERSION` in `setup-opencutroom.sh`

Then bring the lock files along:

```bash
for d in frontend cutroom-mcp docs-site; do (cd "$d" && npm install --package-lock-only); done
cargo update -w
cargo update -w --manifest-path apps/desktop/src-tauri/Cargo.toml
```

Move the `[Unreleased]` entries of `CHANGELOG.md` under `[X.Y.Z] - date` (Keep a Changelog) and update the compare
links at its end. `tests/shell/test_version.sh` keeps the version files equal. Run the round on this commit.

## 3. Tag, image and desktop packages

```bash
git tag -a vX.Y.Z -m "OpenCutRoom X.Y.Z"
git push origin main vX.Y.Z
./opencutroom.sh push
```

`./opencutroom.sh push` runs `scripts/build-push.sh`, which builds the image as `davidamacey/opencutroom:X.Y.Z` and
`:latest`, checks its contents (`scripts/release/check_image_contents.sh`) and scans it with Trivy, and pushes nothing
unless both pass. `scripts/release/trivy_gate.sh` fails on HIGH and CRITICAL findings unless
`scripts/release/trivy-allowlist.txt` names them with a reason. The `image` workflow runs the same gate weekly and on
every change to what goes into the image. A new `.env` from `./setup-opencutroom.sh` uses the published image.

### Desktop packages

Build the packages from the tag, one system at a time:

| System | Command |
| --- | --- |
| Linux | `scripts/build_desktop.sh` |
| macOS, on a Mac | `scripts/build_desktop.sh` |
| Windows | `scripts/build_desktop.ps1` |

Each build writes its packages and a `SHA256SUMS-<os>-<arch>.txt` to `apps/desktop/dist/`. Signing is described in
`apps/desktop/README.md`. Tick the lines of `docs/release/desktop_checklist.md` for each system.

The image and desktop builds make the third-party licence files and stop on a licence `deny.toml` does not allow
([About and licences](../about.md)). Before publishing a macOS or Windows package, keep the FFmpeg source its written
offer promises (`scripts/licenses/ffmpeg.txt`): the FFmpeg 9.0.2 tarball and the builders' library sources, ready to
send for three years.

## 4. The GitHub release

Publish it last, so that the release does not exist before its image does. Attach the desktop packages and their
`SHA256SUMS-*` files from all three builds:

```bash
gh release create vX.Y.Z --title "OpenCutRoom X.Y.Z" --notes-file <the X.Y.Z section of CHANGELOG.md> <packages and SHA256SUMS-* files>
```

The `docs` workflow publishes this site from `main`.

## 5. Check the published release

```bash
FRESH_PUBLISHED=1 scripts/test/fresh_install.sh
```

This runs the one-line installer from GitHub, as a new user does, against the release and its Docker Hub image.
