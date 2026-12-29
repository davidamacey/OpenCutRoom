# Next steps after 0.1.1

**Status (2026-12-28):** an older list; the current position is in [the handoff](08_handoff.md). Since it was written:
items 2 and 3 are done, the pull requests of item 1 are closed, item 6 is closed without being built (preview copies
were built instead), and items 4, 5 (packages published for Windows or macOS), 8 and 9 are still open. "Where things
stand" below is as of 0.2.1.

State on 2026-12-24, and the work left, each item written so a fresh session can pick it up on its own. The owner's
standing answer to a licence or design question is "use best practice and industry standard"; decisions made that way
are recorded in [`00_plan.md`](00_plan.md) §10.

## Where things stand

- **Released:** [v0.2.1](https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.2.1) (Latest), v0.2.0, v0.1.1 and v0.1.0.
  - Image `davidamacey/opencutroom:0.1.1` and `latest`.
  - Linux `.deb` and `.AppImage` on the release.
  - Docs at <https://davidamacey.github.io/OpenCutRoom/>.
- **Checks:** every release-round tier passed on the 0.1.1 commits, and a fresh install from the published release
  passed. CI, the image workflow and the docs workflow are green on `main`.
- **Engine:** Scarlet v0.1.1666 plus 15 patches (`engine/patches/0001`–`0015`), exported from the Scarlet branch
  `opencutroom/fixes-v0.1.1666`. Moved from v0.1.1538 on 2026-12-26; 0.1.1 shipped the old tag. The `ocr/<lane>` branches
  stay on the old tag.
- **Owner decisions:** all of release plan D1–D14 are settled, except D7 and D8 (below). Code signing waits (D9,
  D10).

## Work left, in a sensible order

### 1. Dependabot pull requests #2 and #3

Both fail CI. The config was fixed in `fa7ad9c`, and a recreate was asked for on 2026-12-23.

- **#2 (Rust group):** it moves the workspace `Cargo.lock` but not `apps/desktop/src-tauri/Cargo.lock`, so the
  desktop's `--locked` clippy, test and deny steps fail. The new config lists both folders in one group.
  - If the recreated PR still moves only one lock, update the desktop lock in a branch with
    `cargo update -p <crates>` (`--manifest-path apps/desktop/src-tauri/Cargo.toml`), then push.
- **#3 (web group):** `tsc --noEmit` fails in `cutroom-mcp` with the new versions.
  - Read the type errors, fix the code or hold back the one package, and record why in `.github/dependabot.yml`.
- Merge each with a merge commit once it is green; never squash.

### 2. Suite connectors and proxies (done)

The suite and provider clients take their builder from `cutroom_core::net`, which uses the standard proxy variables for
addresses on the internet and reaches addresses at home directly. `tests/proxy.rs` in `cutroom-engine`, `-suite` and
`-gen` check it with a mock proxy, and `docs-site/docs/configuration/environment-variables.md` documents it.

### 3. Render watchdog: the final join (done)

A film render stops after 30 minutes without progress. Once every section is drawn (engine progress 0.97) the engine
reports nothing while it finishes the sound mix and joins the sections, so that step has its own 2-hour window
(`ASSEMBLY_STALL` in `crates/cutroom-engine/src/exports/film.rs`).

Measured on 2026-12-27 with FFmpeg alone, not through the engine: a stream-copy concat with `+faststart` of 4K H.264
took 10 s for 5 minutes of film (1.6 GB) and 23 s for 15 minutes (4.9 GB) on a local SSD. Extrapolated to two hours
(about 40 GB) that is about 3 minutes; a slower disk or a longer, higher-bitrate film takes several times that. The
engine normally copies the packets itself (`joinMovies`), which was not measured; FFmpeg is its fallback.
The sound mix can also finish inside this step (for example when every section is cached): encoding two hours of
AAC alone took 7 minutes on the same, busy machine.

### 4. A smaller desktop package

The deb is 296 MiB (739 MiB unpacked); the AppImage is 869 MiB.

- **Two copies of Node, about 120 MiB:** `scarlet-engine` is a Node single-executable application (141 MiB), and
  `cutroom-node` (122 MiB) runs the assistant host and tool server.
  - Running the engine's built JavaScript on the shared `cutroom-node` would remove one copy.
  - Engine code that checks `isSea()` (for example `apps/server/src/transcribe/uhm.ts`) must then find its runtimes
    the non-SEA way.
- **`whisper-cuda`, 49 MiB:** only NVIDIA users need it; it could become an optional download.
- Measure the size before and after, and keep `scripts/build_desktop.sh`'s check that the AppImage's programs are
  unchanged.

### 5. macOS and Windows desktop builds

- `scripts/build_desktop.sh` runs on a Mac. `scripts/build_desktop.ps1` runs on Windows (a Windows test laptop is
  available).
- GPL FFmpeg static builds may ship in both (decision 10). The source offer is in `scripts/licenses/ffmpeg.txt`.
- **Unsigned for now:** the macOS DMG then works for testing only, and Windows shows a SmartScreen warning. The
  release notes must say so.
- Follow `docs/release/desktop_checklist.md` and the `tauri-desktop` skill. Each installer must be driven by a person
  on its own OS.

### 6. Player: direct play of an untouched clip

A stretch of the timeline that is one untouched clip could play the original or its proxy directly, so a cut plays at
once while effects render.

- **Today:** everything goes through Scarlet's cut stream, in 4-second sections.
- **Background:** `.claude/work/review/editor-pass.md`, item 2 of the professional-editor list (a local file).
- **Closed 2026-12-28, not built:** [14](14_direct_play_plan.md) §1 has the timings. Direct play needs a preview copy,
  which only servers with a GPU had. Now servers without one make them too (engine patch 0018), which helps every
  stretch, not only untouched clips.

### 7. Engine follow-ups

- **`/changes` paging:** paging the engine's `/changes` list needs a Scarlet patch.
- **Repeated reads:** the mixes bar, the review panel and takes each read the timeline again after every save. Share
  one read.
- **Native renderer:** `packages/render/src/nativePlan.ts` (macOS) does not yet draw blurs at preview size, as patch
  0013 does for FFmpeg previews.
- **Scarlet's own tests:** v0.1.1666 loosened the timing of the two render tests that failed on a busy machine
  (`chipWatch`, `nativeFrames`). With FFmpeg 9.1, `renders.test.ts` "serves concurrent seeks from one remux" fails by one
  microsecond, on the plain tag too.

### 8. Upstream pull requests to Scarlet (owner's OK for each)

The newest fixes branch in the Scarlet checkout holds one lane merge per fix, in Scarlet's style with tests. **Nothing
goes upstream without the owner's OK.** Ask first, one pull request at a time.

### 9. Still open with the owner

- **D7:** LTX-2 weights licence, clause 20, before generation features are promoted beyond home use.
- **D8:** OpenProcessor write access for library ingest: a person's key with `library.write`, or a service-token
  scope.
- **Confirmed people (audit U-2):** enforced since 2026-12-26: only a name a video's face track calls confirmed
  reaches the assistant's model. The library's person list and a photo's people carry no flag, so those names are not
  sent. A field on OpenProcessor's side would bring back the people list and the people filter for the assistant.

## How to resume

- Read the root `CLAUDE.md`, then this file.
- Engine source: `engine/prepare.sh` once.
- Engine fixes:
  1. Work in a worktree of the Scarlet checkout on a new `ocr/<lane>` branch from `opencutroom/fixes-<tag>`.
  2. Merge it into that branch with the message `Merge ocr/<lane> into opencutroom/fixes`.
  3. Run `engine/export_patches.sh` and commit the new patch.
  - Moving the pin: `engine/scarlet_pin.md`, "Update".
- Several coding agents: the `lane-waves` skill, with worktrees under `.claude/worktrees/`.
- A release:
  1. `scripts/release/bump_version.sh X.Y.Z`, then commit.
  2. `scripts/test/round.sh --expect-head <sha>`. It runs its own stack beside the live instance, on port 5694.
  3. Tag (`git tag -a`) and push.
  4. `./opencutroom.sh push --version=X.Y.Z`.
  5. `scripts/build_desktop.sh`.
  6. `gh release create` with the packages and `SHA256SUMS`.
  7. `FRESH_PUBLISHED=1 scripts/test/fresh_install.sh`.
