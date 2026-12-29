---
description: The release round, then the version, the tag and image, the desktop packages and the GitHub release.
---

# Releasing

A release is one commit that passed the release round, then these steps in this order, as for the sibling apps. The round never tags or pushes; nothing is published until it passes.

## 1. The release round

Run the real-model checks first, on the commit you mean to release: the round leaves them out, and a fix they turn up
means a second round.

```bash
CLAUDE_CODE_VERSION=latest E2E_ASSISTANT=1 E2E_TRANSCRIPT=1 scripts/e2e.sh live-assistant
```

`CLAUDE_CODE_VERSION` puts Claude Code into this test image, which holds none otherwise: never push that image. A
model's choice can fail one of these now and then; read the failure and record it, and do not rerun until it passes.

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

The tiers run in this order: install, precommit, postgres, docs, images, stack, e2e, fresh and, with `ROUND_DESKTOP=1`,
desktop. [Testing](testing.md#release-round) says what each runs.

A tier that runs the image (stack, e2e, fresh) is blocked, not run, unless the image was built from the commit under
test. A red tier is not retried until it passes: fix the cause and rerun it with `--only`.

The round tags its image with the commit only: `:X.Y.Z` and `:latest`, which a running instance's `.env` may name, stay
where they are. The **stack** tier starts its own instance from that image (port 5694) and stops it again, the **fresh**
tier installs it, and the **e2e** tier starts its own throwaway stack
from that image on port 5674; `E2E_PORT` picks another.

The round needs Docker, Trivy, Node with npm, Cargo, `.venv`, `engine/prepare.sh` run once, ports 5674 and 6673 free
and about 60 GB of free disk. Run it as user 1000, the container's user.

## 2. Version and changelog

```bash
scripts/release/bump_version.sh X.Y.Z
tests/shell/test_version.sh
git commit -am "chore(release): X.Y.Z"
```

`bump_version.sh` writes `X.Y.Z` into `VERSION` and into every file that repeats it
([the release number](development.md#the-release-number)), moves the `[Unreleased]` entries of `CHANGELOG.md` under
`[X.Y.Z] - date` (Keep a Changelog) and writes the compare links. It resolves no lock file again and commits nothing.
Run the round on the commit you make.

## 3. Tag, image and desktop packages

```bash
git tag -a vX.Y.Z -m "OpenCutRoom X.Y.Z"
git push origin main vX.Y.Z
./opencutroom.sh push
```

`./opencutroom.sh push` runs `scripts/build-push.sh`, which builds the image as `davidamacey/opencutroom:X.Y.Z` and
`:latest`, checks its contents (`scripts/release/check_image_contents.sh`) and scans it with Trivy, and pushes nothing
unless both pass. `scripts/release/trivy_gate.sh` fails on HIGH and CRITICAL findings unless
`scripts/release/trivy-allowlist.txt` names them with an expiry date and a reason. The `image` workflow runs the same gate weekly and on
every change to what goes into the image. The allowlist holds only Debian findings that have no Debian fix yet; at
each release, delete the lines whose fix has shipped and review the rest before their dates.

The runtime image carries no npm, npx, corepack, yarn or git: nothing in a running container installs packages or runs
git, and npm's own bundled packages were most of the image's Node findings. Scarlet's `scarlet-artifacts` helper is
built with the Go of the Dockerfile's `go` stage (`SCARLET_GO`), not the older Go Scarlet's build script pins; bump that
stage's tag and digest when Go ships a security release. A new `.env` from `./setup-opencutroom.sh` uses the published image.

### No model weights

No image or package may hold an AI model: users download models themselves. OpenTranscribe has the check, which knows
its engine's models by size and checksum and refuses any large model file. Run it from a checkout of OpenTranscribe
that has `scripts/guards/check_image_model_weights.py` (at the time of writing its `next/audio-engine` branch), on the
image before pushing it and on every desktop package, unpacked:

```bash
check=<OpenTranscribe>/scripts/guards/check_image_model_weights.py
python3 "$check" davidamacey/opencutroom:X.Y.Z
dpkg-deb -x OpenCutRoom_X.Y.Z_amd64.deb deb && python3 "$check" deb
./OpenCutRoom_X.Y.Z_amd64.AppImage --appimage-extract && python3 "$check" squashfs-root
```

Exit code 0 is clean, 1 names the weight it found, and 2 means it could not check, which also stops the release. For a
dmg, mount it and pass its folder.

### Desktop packages

A release can ship the Docker image alone: the packages take their own machines and time, so they are built when
wanted, not for every release (owner, 2026-12-28). When they are, build them from the tag, one system at a time:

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

Publish it last, so that the release does not exist before its image does. If desktop packages were built, attach them
and their `SHA256SUMS-*` files; otherwise leave the last argument out:

```bash
gh release create vX.Y.Z --title "OpenCutRoom X.Y.Z" --notes-file <the X.Y.Z section of CHANGELOG.md> <packages and SHA256SUMS-* files>
```

The `docs` workflow publishes this site from `main`.

## 5. Check the published release

```bash
FRESH_PUBLISHED=1 scripts/test/fresh_install.sh
```

This runs the one-line installer from GitHub, as a new user does, against the release and its Docker Hub image. With
`FRESH_JOURNEY=1` it also adds footage on each new install, transcribes it, cuts by a word and exports the film. That
downloads the Whisper model each time, and needs `engine/prepare.sh` run once and `npm install` in `frontend/`.
