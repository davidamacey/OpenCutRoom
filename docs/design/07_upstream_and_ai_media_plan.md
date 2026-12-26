# Plan: upstream Scarlet, AI media, every review fix, and the features still missing

Version 2, 2026-12-26. Replaces the short draft of the same day. The owner's instruction: implement **all** upstream Scarlet features and **all** bugs and fixes found in the review.

Written from the code at `0e353ad` (0.1.1, Scarlet v0.1.1538 plus 13 patches), Scarlet at `v0.1.1666`, and six review reports in `.claude/work/review-2026-12-26/` (local, not committed): `setup.md`, `rust.md`, `web.md`, `upstream.md`, `features.md`, `ai-media.md`. The reports hold the evidence and line numbers; this file says who fixes what, in which order. No lane's design was built or run to write it.

Contents: §1 bottom line, §2 owner decisions, §3 waves, §4 rules for every lane, §5 lane cards, §6 ledger, §7 what is excluded, §8 sources and what is not verified.

## 1. Bottom line

- **43 lanes in 8 waves**, after the two lanes already running, plus an owner-attended desktop session. Each wave ships alone and ends with one test round.
- **Order:** finish the bugs (wave 1), measure the reels (gate E1), then give the assistant real knowledge of the footage (waves 2 and 3), the "Make a video" page (wave 4), the hand-editing tools (waves 3 to 5), and engine work last (waves 6 and 7).
- **Most "missing" features already sit in Scarlet's engine.** Multicam, colour wheels, titles, beats, shot cuts, folders and style learning have engine routes or operations today. Those lanes are mostly page work.
- `features.md` proposed new code for shot-cut detection and media folders. The engine already has both (`/media/:id/picture-cuts`, `/media/:id/organize`), so neither is built here.
- **The end-to-end suite is flaky at `0e353ad`.** Two runs, 51 of 52 each, a different test each time, both failing only in the console and network monitor. Lane `e2e-flaky` finds and fixes the causes first, because every later wave is judged by that suite. The published 0.1.1 passed its fresh install, with and without a GPU.

### Size

Sizes are my judgement of the output an agent has to write: S about 30,000 tokens, M about 80,000, L about 200,000. That gives 3 S, 29 M and 11 L, about **4.6 million output tokens**. At an agent's writing speed that is about 9 hours one after another, or about 3.5 hours with each wave's lanes side by side. Add one round per wave (the last took 17 minutes with a warm image cache). Not included, because nothing measured gives a basis: Rust and engine compile time, fix rounds, waiting for a decision, and the owner's own viewing.

## 2. Owner decisions

| # | Question | Recommendation | Blocks |
| --- | --- | --- | --- |
| D1 | `00_plan.md` §6 lists **colour grading under "Never"** and §1 says "not Final Cut or Resolve". Allow hand grading (wheels, curves, qualifier, windows, scopes)? | **Yes.** The engine already does it for the assistant. Keep node compositing and plugins under "Never". The first commit of `color-panel` changes both sections | `color-panel`, `scopes` |
| D2 | May OpenCutRoom **write to OpenProcessor** (open item D8 of 06): a memory made from a prompt, and project footage sent in for analysis? | **Yes**, with a person's key made only for this, and only when the editor presses the button | `op-write` |
| D3 | "Make a video": is **one approval of the whole pick list** enough? | **Yes.** The list shows every item, and any can be removed first | `make-page` |
| D4 | Spend API credit and send footage frames to Claude for the **before and after measurement** (three sets, three runs each)? | **Yes**, on sets you choose. It also settles gates G1 and G2. The estimate is $1 to $1.50 a run (`ai-media.md` §4, not measured) | gate E1 |
| D5 | **Hearing.** Nothing in the web build can listen to sound. Use a local model that hears through Hearth, or a second cloud assistant? | **Local**, so family sound stays at home | `hearing` |
| D6 | **AI masks.** SAM 3 has its own licence: copies must carry it, and some uses are barred | **Use it as a separate suite service, never ship the weights here.** The suite has no mask route yet, so one must be built there first | `ai-masks` |
| D7 | **LTX-2 weights licence**, clause 20 (06 §9) | Leave as is: home use only, not promoted | nothing here |
| D8 | **Unmerged upstream pull requests** (360° reframing, VA-API and Vulkan, five speed fixes): wait, or carry them as our own patches? | **Wait.** `pin-2` takes each one once merged. #1548 and #1645 conflict with Scarlet's own `main` | `pin-2` |
| D9 | **macOS and Windows packages:** someone must install and drive each on its own system | One attended session after wave 4, unsigned, and say so | desktop session |
| D10 | **Offer our Scarlet fixes upstream?** | One at a time, asked each time. Start with `ocr/preview-blur`, then the portrait contact sheet | nothing here |

One more needs OpenProcessor rather than the owner: it sends no "confirmed" flag for a person, so "only confirmed people" cannot be enforced (06 §9, audit U-2). Lanes use named people only and say so.

## 3. Waves

```text
wave 0  pin, fixes                                                              (running)
wave 1  e2e-flaky (merged first)  setup-rest  rust-jobs*  rust-engine  web-timeline  web-player
        skills-results  test-stack
gate E1 baseline reels on the new engine (coordinator and owner, D4)
wave 2  library-facts  engine-media  quick-actions  timeline-beats  transcript-edit  batch-export*
wave 3  overview  reel-music  local-models*  media-bin  color-panel(D1)  multicam
wave 4  make-page(D3)  reel-check  scopes*(D1)  title-tool  ow-tools  gen-frames
gate E2 the E1 sets again; the owner compares old and new blind
wave 5  keyframe-curves  trim-view  meters  cues-send*  music-fit  styles-page  direct-play
wave 6  adjustment-clips  op-write*(D2)  fcpxml-import  desktop-slim  shortcuts
wave 7  compound-clips  smooth-motion*  hearing(D5)
wave 8  ai-masks*(D6 and a suite service)
any gap pin-2 (alone, once the upstream pull requests merge)
```

`*` marks the wave's **contract owner** (§4). A lane that waits for a decision is dropped from its wave, not the wave from the plan; it joins a later wave whose files it does not touch.

### Closing a wave (coordinator)

1. Merge the lanes `--no-ff`, one at a time. For an engine lane, merge `ocr/<lane>` into the Scarlet fixes branch, run `engine/export_patches.sh`, then `engine/prepare.sh`.
2. Regenerate the contract: write `crates/cutroom-server/openapi.json` and `frontend/openapi.json` with the ignored-by-default writer in `app_tests.rs`, then `npm run gen:api`. Commit it on its own.
3. Hooks of both stages with `--all-files`.
4. **One round:** `scripts/test/round.sh --expect-head <sha>`. Red goes back to one lane, then `--only <tiers>` for what the fix touched. A failure that passes on a second run is still a failure: give it a ledger row and a lane.
5. Open the page in a browser (`DISPLAY=:11`) and try each new feature once by hand.
6. An Opus reviewer reads the merged diff: standards followed, no duplicated test or build step, no library reinvented.
7. Update `CHANGELOG.md`, this ledger and `06_next_steps.md`. Remove the worktrees, branches, `.claude/tmp/<lane>` and each lane's cargo target. The data disk was at 83% on 2026-12-26, and the cleanup threshold is 85%.

### Gate for wave 0

`pin` changes the engine under everything, so before wave 1 starts:

- check for a Scarlet tag newer than v0.1.1666 and take it if it fixes a regression;
- back up engine data before the first start, because upstream adds tables and going back was not checked;
- by hand: a recording over two hours, an iPhone HDR clip (still and playback match), a multi-GPU preview, a "Before" preview, Keep and Reject on a long video, one reel from a prompt with Double-check on.

### Gates E1 and E2: are the reels good?

Not a coding lane. Three sets the owner picks (a trip, a party, a talking video), one fixed prompt each, same model and effort, three runs. Record tokens per step from Scarlet's run log, minutes, cost, calls before the first proposal, and the owner's keep or reject with a reason. Results go in `.claude/work/`, because they describe private footage. E2 repeats E1 after wave 4; the target is about 25% less context at the end, a first look in two calls or fewer, and the owner preferring the new reel.

### Measurement for 06 §3 (the final join)

During the wave 1 round, on the new pin: render a two-hour 4K timeline on the CPU and time the step from 0.97 to done. Upstream #1835, #1850, #1885, #1895 and #1901 change this path, so an older number would not count. Under 10 minutes: close the item with the number in 06. Otherwise `batch-export` gives the join its own window in `film.rs`.

## 4. Rules for every lane

Read first: `CLAUDE.md`, this section, your card, then the ledger rows with your lane's name and their evidence in the report. The common lane rules of `02_build_plan.md` §4 apply, with the tag now that of `engine/scarlet.pin`.

### Isolation

- Worktree `.claude/worktrees/<lane>`, branch `lane/<lane>`. Only the files your card names. Anything else goes in the hand-back.
- **Seam commit.** Before a wave starts the coordinator commits its shared lines, so no two lanes edit one file: `mod` lines in `lib.rs`, router merges in `app.rs` and `wire/mod.rs`, `register…` calls in `cutroom-mcp/src/server.ts`, mounts in `Editor.svelte`, `Player.svelte` and `ClipInspector.svelte`, sidebar entries in `docs-site/sidebars.ts`, each pointing at an empty module, component or page the lane then fills.
- **Contract owner.** Only the starred lane commits `openapi.json` and the generated types. Another lane may add Rust routes when no page of its own uses them in that wave; the coordinator regenerates at merge. The contract test runs at pre-push, so such a lane commits normally and reports it.
- `Cargo.toml` and lock files: only the lane whose card says so. `CHANGELOG.md`, `scripts/guards/tiers.toml`, `06_next_steps.md` and this file: the coordinator.
- **Engine lanes** work in the Scarlet checkout, in a worktree on `ocr/<lane>` cut from the fixes branch, in Scarlet's style, with its tests. They hand back the branch. Nothing is pushed upstream.

### Checks, standards and models

**Checks in a lane:** the tests you touch, seen red then green; `cargo clippy -p`, `cargo fmt`; `npm run check`, `npx vitest run <files>`, `npx eslint <files>`; hooks on touched files. No Docker, engine run, Playwright, full suite or GPU, except where a card allows it. End-to-end specs are written and reported as "pending wave run".

**Standards.** Each card lists its codes:

| Code | Standard | How it is checked |
| --- | --- | --- |
| R | `rules/rust.md`: no unwrap, typed errors, time limits, bounded tasks, child processes off the async threads | clippy, `cargo test`, review |
| A | `rules/api.md`: thin handlers, long work as a job, bounds, 429 or 503 with `Retry-After` when full | contract test, route tests, review |
| D | `rules/database.md` on SQLite: SQL only in `cutroom-core/src/store/`, keyset paging, new migration at the end, index per query | query-plan test, migration test |
| S | `rules/svelte.md`: runes, `#lib`, tokens, no second copy of something in `ui/` | svelte-check, eslint, design-rule scan, vitest |
| H | shell and Docker rules | shellcheck, shfmt, `tests/shell/`, compose-config hook |
| P | privacy: place names not coordinates, named people, library and service text marked untrusted, footage leaves only when picked | unit tests named in the card |
| V | every assistant change to the timeline is a proposal the editor keeps, revises or rejects; never `autoApprove` from Rust or MCP | a test that the request body has no `autoApprove` |
| E | Scarlet's own rules and tests, a header saying why the patch exists | Scarlet's tests, `export_patches.sh`, `check_copies.sh` |

Every lane also updates its `docs-site/docs/` pages in the same change, reports a test path that no tier covers, and cites the library pages it read.

**Models:** Sonnet for implementation, Opus where a mistake is expensive or the design is open. Effort `medium` unless the card says otherwise.

## 5. Lane cards

Short paths: `core`, `engine`, `suite`, `gen`, `server`, `tools` are `crates/cutroom-<name>/src`; `web` is `frontend/src/lib`; `docs` is `docs-site/docs`.

### Wave 0 (running, not re-planned)

- **`pin`:** Scarlet to v0.1.1666 or newer, 13 patches re-exported, contract tests, Double-check switch, restore cut words.
- **`fixes`:** setup H1, H2, H3, M1, M2, M5, M8, M9; Rust R1, R2, R4, R6; web W1, W2; Dependabot `zod` and `@types/node`.

What they leave out is in wave 1. If either hands back something unfinished, add it to the wave 1 lane that owns the file.

### Wave 1: finish the bugs

#### `e2e-flaky` (M, Opus, high; merged before the others)

- **Goal:** the suite gives the same answer on the same commit. Ledger TE1 and TE2.
- **Evidence:** `.claude/tmp/round-review/e2e.log` and `e2e-rerun.log`. Both failures come from `frontend/e2e/support/monitor.ts`; every step of each test passed.
- **Files:** `web/api/http.ts` and `http.test.ts`, `web/engine/events.svelte.ts`, `web/components/shell/AppSidebar.svelte`, `frontend/src/routes/login/+page.svelte`, `frontend/e2e/auth.spec.ts`, `frontend/e2e/support/`, `frontend/playwright.config.ts`, `scripts/e2e.sh`. This lane **may** start the e2e stack, alone on the host.
- **TE2, `auth.spec.ts:12`, `POST /auth/logout net::ERR_ABORTED`.** Two causes fit the code. Read the kept trace first to see which navigation came first:
  1. **A second navigation wins.** The server deletes the session before it answers. Any other request then gets a 401, and `sessionFetch` calls `toLogin()`, which leaves the page while the sign-out is still in flight. This is a real fault: the answer that clears the cookie can be lost, and behind the home gate the user lands on `/login` and never reaches the gate's own sign-out page.
  2. **The page leaves too early.** `logout()` calls `location.assign` when the status arrives, without reading the 204 to its end, so Chromium reports a finished request as aborted. `login()` does the same, and `auth.spec.ts` already excuses that with `SIGN_IN_LEFT`.
- **Fix:** a "signing out" state in `http.ts` that makes `toLogin()` do nothing while a sign-out is pending, and is cleared if the sign-out fails; the event socket stops first, so its probe cannot redirect. Read the answer to its end in both `login()` and `logout()` before leaving. Then **remove** `SIGN_IN_LEFT`; add no new exception.
- **TE1, `export.spec.ts:24`, four reads with `net::ERR_NETWORK_CHANGED`.** Chromium gives this when the host's network interfaces change. The kernel log shows container interfaces appearing and going about every three seconds at 18:07:37 to 18:07:49, inside that run, on a host that runs many other stacks. That fits, but does not prove it. Reproduce with a loop that creates and removes a Docker network, then run the browser where the host's interfaces cannot reach it: Playwright's own image, same version, on the stack's network.
- **Also:** `SCARLET_BACKGROUND_PREP=0` (#1798) in the stack `e2e.sh` starts, except for the playback specs that need it.
- **Red first:** vitest: a 401 on another request during a sign-out does not navigate, and with a gate address the only navigation is to the gate; `assign` is not called before the body has ended; a refused sign-out lets a later 401 redirect again. Playwright: hold the sign-out answer with `page.route` while another request gets a 401.
- **Done when:** `auth.spec.ts` passes 30 times in a row, and the whole suite passes 3 times with the network loop running. No retries, no new allowlist entry.
- **Docs:** `developer-guide/testing.md`. **Standards:** S, H.

#### `setup-rest` (M, Sonnet)

- **Goal:** setup M3, M4, M6, M7, M10 and L1 to L11.
- **Files:** `setup-opencutroom.sh`, `opencutroom.sh`, `scripts/common.sh`, `scripts/build_desktop.{sh,ps1}`, `docker-compose.prod.yml`, `docker/entrypoint.sh`, `engine/prepare.sh` and its test, `CONTRIBUTING.md`, `tests/shell/`.
- **Changes:**
  - M3: `update` pulls with `--policy always`; a local build gets its own tag so it cannot stand in for the published image.
  - M4: `check_platform` stops early for anything but Linux x86_64 (WSL2 counts as Linux and is documented as untested), and checks the Compose version that `!reset` and `!override` need. L11: detect rootless Docker and SELinux enforcing, and say what to do.
  - M6: add `docker-compose.gate.yml` to `STANDALONE_FILES`, with a test that every compose file the install docs name is in the list.
  - M7: after a failed `up --wait`, print the last log lines and the troubleshooting link; tell "permission denied" from "not running".
  - M10: run `npm ci` whenever the lock file's hash differs from the one stored beside `node_modules`.
  - L1: read `docker info` once into a variable. L2: link the NVIDIA toolkit when `nvidia-smi` works and Docker has no GPU. L3: drop the GPU overlay from `COMPOSE_FILE` when no GPU is left. L4: refuse `--new-password` when a password file is set. L5: name exported variables and ask before storing them; when not interactive, store only `CUTROOM_*`. L6: resolve the restore path before changing folder. L7: write `VERSION` into the backup, check free space, document rollback. L9: `shasum -a 256` where `sha256sum` is missing, and no `@Q`.
- **Red first:** one case per item in `test_setup.sh`, `test_opencutroom.sh`, `test_common.sh`, with fake `docker`, `uname`, `stat` and `getenforce` on `PATH`.
- **Docs:** `installation/{requirements,install,security}.md`, `getting-started/quick-start.md` (L8), `operations/{update,backup-restore,troubleshooting}.md`, `configuration/compose-files.md`; L10 in `CONTRIBUTING.md`.
- **Standards:** H.

#### `rust-jobs` (L, Opus, high; contract owner)

- **Goal:** R3, R5, R7, R8, R9, R11, R12 and Rust test gaps 3, 4, 6, 7, 8.
- **Files:** `core/{jobs,sweep}.rs`, `core/store/{jobs,takes}.rs`, `suite/{error,http,pull}.rs`, `suite/voice/{error,jobs,routes}.rs`, `server/{lib,delivery}.rs`, `server/wire/{suite,voice}.rs`, `gen/{jobs,routes,takes}.rs`, both `openapi.json` files, `web/api/generated/`.
- **Changes:**
  - R3: `core::sweep` empties `voice/work` and removes `.part` files under `imports/` and `generated/` at start, before jobs are accepted, on the blocking pool. It follows no symbolic link and logs a count.
  - R5: the pull records each link as its item is imported. A job body can store a partial result that survives cancel and time-out, and the job answer carries it.
  - R7: a `Busy` variant in both error types, 429 with `Retry-After`, as exports answer today.
  - R8: `FINISH` and `SET_RUNNING` gain `AND state IN ('queued','running')`; no row changed means the other side won, and the body stops.
  - R9: `finish_job` retries with a bounded backoff, then logs at error level.
  - R11: discard the file on a definite refusal, keep it on a time-out. R12: ask the store which take of the clip was used last instead of guessing from one page.
- **Red first:** a kill leaves a scratch file that the next start removes; cancel at item 2 of 3 leaves two links and a partial result; full queue is 429 for pull and voice; finish against cancel in both orders; takes over two pages with the used one on the second.
- **Docs:** `api-reference/overview.md` (429). `integrations/suite.md` belongs to `rust-engine`: report any line it needs. **Standards:** R, A, D.

#### `rust-engine` (L, Opus, high; owns `Cargo.toml` and every Cargo lock file)

- **Goal:** R10, R13 to R19, the proxy decision (06 §2), Dependabot #2, and Rust test gaps 9 to 13.
- **Files:** `Cargo.toml`, `Cargo.lock`, `apps/desktop/src-tauri/`, `core/net.rs` (new), `core/store/mod.rs`, `suite/{net,ingest}.rs`, `gen/{engine,hearth/mod}.rs`, `tools/{keys,host}.rs`, `engine/{supervisor,agent,transcribe,launch}.rs`, `engine/providers/{mod,check,compose}.rs`, `server/{background,transcription,import_guard,main,proxy,suite_check,app_tests}.rs`, the two `tests/proxy.rs`.
- **Changes:**
  - Dependabot #2 first, as its own commit: tokio, tracing, tokio-tungstenite, tonic and tonic-prost in **both** lock files, reading the tungstenite 0.30 changelog for the WebSocket proxy.
  - Proxies and R19: one `core::net` client builder. It honours the standard variables (reqwest's default), except that loopback, private addresses and single-label Docker names always go direct, so a key for a home service never reaches a proxy in clear. Read `reqwest::NoProxy` at 0.13.5 first. The two tests that now demand "no proxy ever" change with the owner's decision in 06 §2; say so in the commit.
  - R10: the desktop uses the user's own `~/.claude` sign-in, as the contract says; the guard goes where `fixes` proved Claude Code reads it (that lane is moving it out of `providers/guard.rs`).
  - R13: guard `sources`, refuse `/devices/*` in the proxy, and trace the bodies the review did not (luts, kits, project backups, media preferences), each with a test.
  - R14: data folder 0700 and databases 0600, on existing installs too. R15: retry OpenTranscribe with backoff while an address is set. R16: pick a new port after a failed start when the configured port was 0. R17: `select!` against shutdown. R18: log a failed "last used" and go on.
- **Red first:** one per item; for the proxy, a public address uses the proxy and `127.0.0.1`, a private address and `opentranscribe` do not; for gap 12, the connection over the WebSocket limit is refused.
- **Docs:** `integrations/suite.md`, `configuration/environment-variables.md`, `ai-providers/overview.md`, `apps/desktop/README.md`. **Standards:** R, A, P.

#### `web-timeline` (L, Opus)

- **Goal:** W3, W5, W6, W8, W9, W10, W12, W13, W14, the shared timeline read (06 §7), and web test gaps 4 and 7 plus the mix-switch half of 2.
- **Files:** `web/{timeline,mixes,inspector,review,takes}/`, `web/editor/session.svelte.ts`, `web/components/{timeline,mixes,inspector}/`, `web/components/projects/Editor.svelte`.
- **Changes:**
  - W3: the switch runs in `timeline.inTurn` and reads the project inside it; edits wait while it runs.
  - W5: for Insert, refuse a sound track only when a clip plays across `at`; `dropMedia` learns the mode before it plans.
  - W6: mute keeps the level, unmute restores it. W10: the inspector builds on `timeline.base` and commits at once.
  - W8: accept blocks without an index line, say how many were skipped, ask whether to replace or add, call `ensureTimeline()` first.
  - W9: a `beforeunload` guard while the controller is busy. W12: use `timelineX(e)` for press and move. W13: prune the selection on a new version, and treat "none found" as nothing to delete. W14: Retry on the empty state.
  - 06 §7: the session holds the head timeline; mixes, review and takes read that one copy.
- **Red first:** a vitest per item; for the shared read, count engine calls after one save.
- **Docs:** `user-guide/timeline-and-transcript.md`. **Standards:** S, V.

#### `web-player` (M, Sonnet)

- **Goal:** W4, W7, W11, W15 and web test gaps 3, 5, 6.
- **Files:** `web/player/`, `web/components/player/`, `web/components/chat/Composer.svelte`, `web/chat/`, `web/gen/`, `web/api/jobFollower.svelte.ts`, `web/transcript/transcriptStore.svelte.ts`, `web/components/transcript/`.
- **Changes:** W4: `load()` resumes with `play()` only when the direction is forward and leaves the reverse timer running. W7: reset the shuttle on `pause` and `ended`, and remove the listeners with the monitor. W11: clear the draft only if it is still what was sent. W15: a message when both the copy and the original fail; stop following a job on 404; an order guard on `refresh()`; "Transcribing" read from the engine's state, so a reload keeps it. New unit tests for `gen/queue`, `transcriptStore`, and `chatStore` load, reconnect and failed read.
- **Red first:** fake timers with a fake media element. **Docs:** a line for `operations/troubleshooting.md`, reported to `setup-rest`. **Standards:** S.

#### `skills-results` (M, Sonnet)

- **Goal:** AI media 5 and 8 (findings A6, B2, C1, C2), the two outdated texts, and the MCP SDK bump of Dependabot #3.
- **Files:** `skills/`, `cutroom-mcp/src/{results,tools,server}.ts` and tests, `cutroom-mcp/package.json` and lock.
- **Changes:**
  - Results drop whole items, never characters; `next_cursor` comes first; the size limit follows the harness (Gemini's lower limit, Claude Code's 50,000 characters).
  - Our copy of `highlight-reel` starts from the **rewritten** upstream one (#1898, #1902) and replaces it by folder name (`engine/skills.rs`), with a header that names the source and tag. All our skills: sentence transcripts first and words only near a cut, batch sheets, 640 px checks, `find_moments`, `cues_get` and `music_beats` where they help, "listen" only when the model can.
  - `family-film` and `find_moments` say that `pull_moments` brings a library item in.
  - Take `@modelcontextprotocol/sdk` 1.32.3 if it type-checks against `@scarlet/mcp`; otherwise hold it in `dependabot.yml` with the reason.
- **Red first:** every result over the limit parses as JSON and keeps `next_cursor`; the skill lint finds only tool names that exist at the new pin.
- **Docs:** `user-guide/editing-with-the-assistant.md`. **Standards:** P, V.

#### `test-stack` (S, Sonnet)

- **Goal:** #1798 for the other tiers, and the setup test gaps that need a stack.
- **Files:** `docker-compose.test.yml`, `scripts/test/`.
- **Changes:** `SCARLET_BACKGROUND_PREP=0` in the test stack. Fresh install also runs an update from inside the install folder, and a plain `docker compose` command. Confirm that Scarlet's two flaky tests (`chipWatch`, `nativeFrames`) are quiet at the new pin; if not, report which.
- **Red first:** the fresh-install cases fail on 0.1.1's scripts. **Docs:** none; report lines for `developer-guide/testing.md` to `e2e-flaky`. **Standards:** H.

### Wave 2: know the footage, and show what the engine has

#### `library-facts` (L, Opus, high)

- **Goal:** AI media 2 and 3 (A1, A2), ranked moments, object, people, date, place and quality search.
- **Files:** `core/store/{migrations,suite_links}.rs`, `suite/op/{read,wire}.rs`, `suite/{privacy,pull,http,facts,shots,measure}.rs`, `server/wire/suite.rs`, `cutroom-mcp/src/{tools,libraryPullTools,factTools}.ts`, `skills/{family-film,highlight-reel,broll-from-library}/`.
- **Changes:**
  - Migration at the end of the list: caption, named people, place, date, original name and a 0 to 5 rating with keywords per media item. Items pulled before are filled in by a bounded job on first use.
  - Read OpenProcessor's `videos/{id}` (`highlight`, `objects`, trim), `/people`, `/moments` and stacks. Serve `GET /api/projects/{pid}/media-facts` (paged) and `GET /api/projects/{pid}/shots` (ranked spans with score, reasons, people, objects, words; one per stack).
  - Files not in the library: a job measures them with FFmpeg `blurdetect` and `ebur128` and the engine's `picture-cuts` and `faces` routes. A clip with no analysis says so.
  - `/api/op/moments` and `find_moments` accept people, dates, place, favourite, quality and object class. A route over the library's `search/understand` returns a sentence's chips, for `make-page`. Tools `media_facts` and `shot_candidates`; the three skills call `media_facts` first.
  - `PUT` for rating and keywords; the page comes in `media-bin`.
- **Red first:** wiremock fixtures from the committed contract; coordinates and hidden people never pass; each filter reaches the server; a stack gives one candidate; query-plan tests; the migration keeps old rows.
- **Docs:** `integrations/suite.md`, `api-reference/routes.md`. **Standards:** R, A, D, P.

#### `engine-media` (M, Opus; engine lane)

- **Goal:** AI media 10, 11, 7 and the per-provider half of 4 and 13; `/changes` paging (06 §7).
- **Branch:** `ocr/ai-media`. **Files in Scarlet:** `packages/render/src/inspection.ts`, `packages/shared/src/{capabilities,client}.ts`, `packages/mcp/src/analysis.ts`, `apps/server/src/transcribe/whispercpp.ts`, `apps/server/src/routes/changes.ts`, `apps/agent/src/providers.ts`. **Here:** `engine/transcribe.rs`.
- **Changes:** six narrow columns when most frames are portrait (both code paths that cap at three); `HELPER_TOOLS` takes more read-only names from the MCP server, so `find_moments`, `media_facts` and `cues_get` reach helpers; the project summary shows a media fact line when one is given; `whispercpp.ts` accepts a `speaker` per segment (it reads none today) and `transcribe.rs` passes OpenTranscribe's on; context and compaction size per provider; keyset paging for `/changes`.
- **Red first:** a 12-frame portrait sheet is about 622x410 and under 400 tokens by the published formula; a two-speaker answer keeps both labels; page two of changes has no repeat.
- **Docs:** none of its own. **Standards:** E, R, P.

#### `quick-actions` (M, Sonnet)

- **Goal:** the engine's assistant features as one-click actions: clips from a long video, chapters, multicam by speaker, automatic mix, rough cut from a pasted script, free music, sound and clips from the web (#1723).
- **Files:** `web/quick/`, `web/components/quick/`, `skills/{chapters,script-cut,auto-mix,find-music}/`.
- **Changes:** `/clips` and `/multi-cam` are Scarlet's own; the four new skills only chain existing tools (`transcript_get`, `timeline_propose`, `multicam_analyze`, `web_sound`, `mix_loudness`, `duckUnderSpeech`). `script-cut` notes the other takes of each line. `find-music` tells the editor that search words leave the house, and records source and licence of each file.
- **Red first:** instruction text per option; tool names exist; `multi-cam` is off with fewer than two cameras. Pending wave run: `web_sound` inside the container.
- **Docs:** `user-guide/editing-with-the-assistant.md`. **Standards:** S, P, V.

#### `timeline-beats` (M, Sonnet)

- **Goal:** beat grid with snapping, split at shot changes, replace, fit to fill.
- **Files:** `web/timeline/{beats,shotCuts,fit}.ts`, `web/timeline/{snap,edits,placement,controller.svelte}.ts`, `web/components/timeline/`.
- **Changes:** `engine.musicBeats` for the music clip, mapped to timeline time through trims and speed, drawn under the ruler and added to the snap points. The engine's `picture-cuts` route lists splits, which the editor applies as one undoable edit. Replace keeps length and effects; fit to fill sets the speed, inside the engine's speed limits.
- **Red first:** beats map through a trimmed, sped-up clip; snap prefers a clip edge over a beat at equal distance; fit refuses past the speed limit.
- **Docs:** `user-guide/timeline-and-transcript.md`. **Standards:** S.

#### `transcript-edit` (M, Opus)

- **Goal:** the rest of #1787: drag paragraphs to reorder the video.
- **Files:** `web/transcript/`, `web/components/transcript/`.
- **Changes:** a paragraph maps to its kept ranges on every track (picture, sound, captions); the move becomes one version built from the engine's own timeline operations, so one undo reverses it. A selection can be dragged too. Keyboard: Alt+Up and Alt+Down. A locked track or a paragraph shared by two overlapping clips refuses with a reason. Restoring cut words comes from `pin`; build on its code.
- **Red first:** picture and sound stay in sync after a move; linked clips and captions follow; undo gives back the same timeline.
- **Docs:** `user-guide/editing-by-transcript.md` (new). **Standards:** S.

#### `batch-export` (M, Sonnet; contract owner)

- **Goal:** #1705, several mixes in one go with a quality report each; social presets; the join window if the measurement asks for it.
- **Files:** `engine/exports/`, `server/wire/exports.rs`, `web/components/export/`, `frontend/src/routes/p/[id]/export/`, `openapi.json` and generated types.
- **Changes:** the film request takes up to 20 mixes; each is its own job with its own cancel. When a file is done, read the engine's `export-reports` route and store the report in the job's result. Presets for YouTube, Shorts, Reels and TikTok set shape, size and loudness from one table that cites each platform's page. The engine's `headless-export` route does several mixes too, but holds one request open for all of them; the job queue gives progress and cancel, so keep ours and say why in the code.
- **Red first:** three mixes give three jobs; one failure leaves the others; a report with a fault shows as a warning.
- **Docs:** `user-guide/exports.md`. **Standards:** R, A, S.

### Wave 3: first look, music, colour, cameras

#### `overview` (M, Opus)

- **Goal:** AI media 1 and 6 (A3, A4): see all footage in one or two calls, and see search results before pulling them.
- **Files:** `suite/{sheet,overview}.rs`, `server/wire/overview.rs`, `cutroom-mcp/src/{overviewTools,tools}.ts`, `skills/{highlight-reel,family-film}/`.
- **Changes:** sheets of 12 cells mixing files, two or three frames each, taken from the best shot in `shots` or else at 20%, 50% and 80%. Rust fetches frames from the engine's frame route (4 at once) and tiles them with FFmpeg `tile` as JPEG. Labels (media id, name, time) go in a text block before each picture, as the vision guide advises, not only into the pixels. Portrait files get their own narrow sheet. Both sides stay under 2,576 px, which also keeps them under the 3,000 px limit for requests of more than 20 pictures. `find_moments` adds one sheet of library thumbnails when the model takes pictures; a text-only model gets the facts instead.
- **Why sheets, not single pictures:** at 320x180 a cell costs about the same either way (84 tokens alone, 86 to 88 in a sheet). Sheets keep the picture count far under the 100 or 600 a request allows.
- **Red first:** 40 clips give 10 sheets or fewer; order and labels match; a text-only provider gets no picture; the answer pages.
- **Docs:** `integrations/suite.md`, `user-guide/editing-with-the-assistant.md`. **Standards:** R, A, P.

#### `reel-music` (M, Sonnet)

- **Goal:** music for a reel without asking, and a memory that keeps its song.
- **Files:** `suite/{music,timeline}.rs`, `suite/op/{read,wire}.rs`, `server/wire/music.rs`, `cutroom-mcp/src/musicTools.ts`.
- **Changes:** list the library's tracks with tempo, mood and licence; a job copies one into the project, with licence and attribution kept with the media. `from_memory` lays the track at `start_s` with `gain_db` and fades. Tools `list_music` and `add_music`. An attribution licence puts a line in the closing card suggestion.
- **Red first:** a memory fixture gives an audio clip at the right place and level; a missing track gives a warning, not a failure; a `cc_by` track without attribution is refused.
- **Docs:** `user-guide/music.md` (new). **Standards:** R, A, P, V.

#### `local-models` (M, Opus; contract owner)

- **Goal:** AI media 4 and 13 (B1, B3, C4).
- **Files:** `engine/providers/{config,proxy,compose,view}.rs`, `server/api/assistant.rs`, `web/components/settings/ai/`, `openapi.json` and generated types.
- **Changes:** context length and inputs (text, image, audio) **per model**, prefilled from the server's `max_model_len` when it sends one. Pass `CLAUDE_CODE_MAX_CONTEXT_TOKENS` for a local model: the docs say it applies on its own to an id Claude Code does not recognise. Cap output tokens in our proxy, because the output variable would also change Claude runs. Haiku 5.5: a choice to compact at 100,000 tokens, the documented minimum, passed only on runs that use it (through `engine-media`'s per-provider value).
- **Red first:** the environment of a 32K model has its limit and a Claude run has none; the proxy lowers `max_tokens` over the cap; an unknown length shows as unknown, not a guess.
- **Docs:** `ai-providers/overview.md`, `configuration/app-settings.md`. **Standards:** R, A, S.

#### `media-bin` (M, Sonnet)

- **Goal:** add from the library to an **open** project; folders, set aside and restore, ratings, keywords, search and sort.
- **Files:** `web/media/`, `web/components/media/`, `web/suite/`, `web/components/suite/`.
- **Changes:** split the picker out of `FromAlbum.svelte` so the new-project dialog and the bin share it; pull into the open project. Folders and set-aside use the engine's `organizeMedia`; ratings, keywords and facts use `library-facts`' routes. Captions and names render as text.
- **Red first:** picking in an open project sends `pull` and makes no project; filters combine; restore brings back the same row.
- **Docs:** `user-guide/media.md` (new). **Standards:** S, P.

#### `color-panel` (L, Opus; waits for D1)

- **Goal:** wheels, curves, hue bands, qualifier, window with tracking, matte view, copy and paste a grade, a stills gallery.
- **Files:** `docs/design/00_plan.md` §1 and §6 (first commit), `web/inspector/grade.ts` and its helpers, `web/components/inspector/grade/`, `LookGroup.svelte`.
- **Changes:** a page over Scarlet's `Grade` type, imported from `@scarlet/timeline`, never copied. While a control moves, ask the engine for a still of the paused frame, newest request wins; the page has no second colour engine. Tracking stays with the assistant, started by a button, and comes back for review. Limits come from the schema.
- **Red first:** every control writes a valid `Grade`; a grade made by the assistant opens and saves without change; reset removes the effect; paste keeps the clip's other effects.
- **Docs:** `user-guide/colour.md` (new). **Standards:** S, V.

#### `multicam` (L, Opus)

- **Goal:** an angle viewer: all cameras in sync, click or press 1 to 9 to cut.
- **Files:** `web/multicam/`, `web/components/multicam/`.
- **Changes:** read the synced tracks Scarlet makes (`v1` program, `mc_1` and up). Show each angle from its preview copy, muted, following one clock, with drift corrected by seeking. A switch is `switchCameraOps` from `@scarlet/timeline`, saved like any hand edit. Building the sync stays with the assistant (`timeline_sync_multicam`), started from this panel, because the measuring lives in its tool. At most nine angles, four playing at once.
- **Red first:** a switch at the playhead makes the expected cut and moves no sound; a switch on an existing cut adds none; angles map through a dialogue cut.
- **Docs:** `user-guide/multicam.md` (new). **Standards:** S.

### Wave 4: one sentence to a video

#### `make-page` (M, Opus; waits for D3)

- **Goal:** a "Make a video" box on the projects page: words, source (album, search, files), length, shape, music.
- **Files:** `frontend/src/routes/+page.svelte`, `web/components/projects/MakeVideo.svelte`, `web/suite/make.ts`, `frontend/e2e/make-video.spec.ts`.
- **Changes:** show the sentence's chips (route from `library-facts`), then a list of ranked picks the editor can prune; one approval creates the project, pulls, adds the song and starts `/prompt-reel`. Each step shows, can be cancelled, and can be resumed after a reload. No library: the box takes files.
- **Red first:** nothing is pulled before the approval; a failed pull keeps the project and says what is missing; the spec runs with a fake OpenProcessor.
- **Docs:** `user-guide/make-a-video.md` (new), `getting-started/first-project.md`. **Standards:** S, P, V.

#### `reel-check` (M, Opus; merged before `make-page`)

- **Goal:** a measured check of a finished cut, and the `/prompt-reel` skill that uses it.
- **Files:** `engine/reel_check.rs`, `server/wire/reel.rs`, `cutroom-mcp/src/reelTools.ts`, `skills/prompt-reel/`.
- **Changes:** from the proposed timeline and the engine's beats: each cut's distance from a beat, gaps, repeated or overlapping source spans, near-duplicates from the same stack, length against the target, shots too short to read. The skill order is facts, overview, shots, music, assemble, check, Double-check. The check reports; it changes nothing.
- **Red first:** hand-made timelines, one per fault, and one clean.
- **Docs:** the skill table in `user-guide/editing-with-the-assistant.md`; a paragraph for `make-a-video.md` goes to `make-page`. **Standards:** R, A, V.

#### `scopes` (M, Sonnet; contract owner; waits for D1)

- **Goal:** waveform, RGB parade, vectorscope and histogram beside the player.
- **Files:** `server/scopes.rs`, `web/components/scopes/`, `openapi.json` and generated types.
- **Changes:** `GET /api/projects/{pid}/scopes?version=&t=&kind=` takes the engine's frame and runs FFmpeg's own `waveform`, `vectorscope` and `histogram` filters, off the async threads, at most two at once, five seconds at most. The page asks when paused or 300 ms after a drag, and drops late answers.
- **Red first:** a grey ramp gives a straight diagonal; a bad kind is a 422; the third call at once waits and is bounded. Check first that the image's FFmpeg has the filters: only the development host's was checked.
- **Docs:** `user-guide/colour.md`. **Standards:** R, A, S.

#### `title-tool` (L, Opus)

- **Goal:** titles by hand from templates, and safe-zone guides for phone formats.
- **Files:** `web/titles/`, `web/components/titles/`, `web/components/player/SafeZones.svelte`.
- **Changes:** a form over the engine's saved HTML graphics (`styleGuides`, `startGraphicRender` with `previewOnly`). Ship six templates of our own (title, lower third, chapter card, place and date, quote, closing credits). Text goes in as fields, never as markup; a missing font is named with the installed choices. A placed title can be edited and rendered again. Guides for 9:16, 4:5 and 1:1 also show when a caption leaves the zone.
- **Red first:** `<script>` in a title is plain text; the render body matches the engine's schema; a caption outside the zone is flagged.
- **Docs:** `user-guide/titles.md` (new). **Standards:** S.

#### `ow-tools` (M, Sonnet)

- **Goal:** Open WebUI can create a project and ask for a reel.
- **Files:** `crates/cutroom-tools/src/`, `server/wire/tools.rs`.
- **Changes:** create a project, find library items (names and dates only), pull a list of up to 20 named ids, and start a reel. Each needs the `read+run` scope and the existing rate limit. The description tells the model to show the list and get a yes first.
- **Red first:** a `read` key is refused; answers hold no coordinates or transcript; repeating a call with the same request id starts one job.
- **Docs:** `integrations/open-webui.md`. **Standards:** R, A, P.

#### `gen-frames` (S, Sonnet)

- **Goal:** AI media 12, first **and last** frame for gap fills.
- **Files:** `crates/cutroom-gen/src/`, `cutroom-mcp/src/tools.ts`, `skills/fill-gap/`.
- **Changes:** a `last_frame` capability read from Hearth's status, used only when a model declares it. Hearth's gateway takes one `input_reference` today, so without it the prompt rewrite gets both neighbouring frames instead, on a model that takes pictures.
- **Red first:** no second picture is sent to a model that does not declare it. **Docs:** `user-guide/generating.md`. **Standards:** R, P.

### Wave 5: the editing desk

| Lane | Size, model | Files | Changes | Red first | Docs | Std |
| --- | --- | --- | --- | --- | --- | --- |
| `keyframe-curves` | M, Sonnet | `web/inspector/keys*.ts`, `web/components/inspector/{KeyList,KeyedParam,CurveEditor}.svelte`, `MotionGroup.svelte` | Curve editor over the engine's easing, with its presets and cubic-bezier points. **#803:** check that keyed crop, rotation, masks and bezier each reach the page, and add what does not | a bezier made here equals the engine's at 20 points; keys survive a trim | `user-guide/keyframes.md` (new) | S |
| `trim-view` | M, Sonnet | `web/timeline/trimView.ts`, `web/components/timeline/TrimView.svelte` | Two-up view while trimming: last frame out, first frame in, for ripple, roll, slip and slide. Frames from the engine's frame route, newest request wins | right frames for each tool; at most two requests waiting | `user-guide/timeline-and-transcript.md` | S |
| `meters` | M, Sonnet | `web/player/meters.ts`, `web/components/player/Meters.svelte` | Peak and RMS from a Web Audio `AnalyserNode` on the player; integrated loudness from the engine's `mix-loudness`. One source node per media element, kept for its life | a -12 dB sine reads -12 dB; playback still sounds with meters off | `user-guide/sound.md` (new) | S |
| `cues-send` (contract owner) | M, Sonnet | `suite/cues/`, `server/wire/cues.rs`, `web/cues/`, `web/components/cues/`, `openapi.json` | The job of `04_editing_cues_plan.md` §2.1: extract sound, upload, poll with backoff, link, offer to delete the remote copy. Only on the button | wiremock: upload, poll, link; cancel deletes the scratch file; a missing scope is named | `user-guide/editing-cues.md` | R A S P |
| `music-fit` | M, Opus | `engine/music_fit.rs`, `server/wire/music_fit.rs`, `cutroom-mcp/src/musicFitTools.ts`, `skills/music-fit/` | Fit a song to a length by cutting whole bars from the engine's beats, keeping intro and ending, short crossfades at joins; proposed as a change. No time-stretching in the first version | joins fall on bars; the result is within half a bar of the target; too short a song says so | `user-guide/music.md` | R A V |
| `styles-page` | M, Sonnet | `frontend/src/routes/styles/`, `web/styles/`, `web/components/styles/` | Learn a style from reference videos (`learn*`, `styleGuides*` in the engine client), pick one per project, and list saved shots. Says that frames go to the chosen model | session states, failed video, delete with confirm | `user-guide/styles.md` (new) | S P |
| `direct-play` | L, Opus, high | first its own plan file in `docs/design/`, then `web/player/{controller.svelte,stream,direct}.ts`, `frontend/e2e/playback.spec.ts` | 06 §6: play a stretch that is one untouched clip from its preview copy, and swap to the rendered section when ready. The plan names what counts as untouched, the hand-over at a cut and the sound path. **Coordinator approves the plan before code** | any effect, mask, speed or mix setting turns it off; no jump over a frame at the hand-over | `architecture/overview.md` | S |

### Wave 6: engine clips, the library, the desktop

| Lane | Size, model | Files | Changes | Red first | Docs | Std |
| --- | --- | --- | --- | --- | --- | --- |
| `adjustment-clips` | L, Opus, high; engine lane `ocr/adjustment-clips` | Scarlet `packages/timeline/src/{timelineSchema,ops}.ts`, `packages/render/src/{graph,segmentKey}.ts`, interchange notes; here `web/timeline/adjust.ts`, `web/components/timeline/AdjustClip.svelte` | A clip with effects and no picture, applied to what is below for its length. Exports to Final Cut and OTIO list it as left out | two tracks under one grade render as one; the section cache notices a change; old timelines still parse | `user-guide/timeline-and-transcript.md` | E S |
| `op-write` (contract owner, D2) | M, Opus | `suite/op/write.rs`, `suite/memory_job.rs`, `server/wire/op_write.rs`, `web/components/suite/SendToLibrary.svelte`, `web/components/projects/MakeVideo.svelte`, `openapi.json` | `from_prompt` as an instant first draft; send project footage to the library so it can be searched and analysed. Check the scope each route needs first | off without the write key; nothing is sent without the button; a retry makes one memory | `integrations/suite.md` | R A S P |
| `fcpxml-import` | M, Opus | `web/media/fcpxml.ts` and tests, `web/components/media/FcpxmlImport.svelte`, `NOTICE` | Final Cut's XML back in, as a change to review, beside the OTIO import. Start from the logic of LTX-Desktop's `timeline-import.ts`, after checking its licence and crediting it; parse with the browser's `DOMParser` | round trip of our own export; a real Final Cut file; missing footage is named; a DTD or entity does nothing | `user-guide/exports.md` | S V |
| `desktop-slim` | M, Opus | `scripts/build_desktop.{sh,ps1}`, `apps/desktop/`, `engine/prepare.sh`, Scarlet `ocr/shared-node` if needed | 06 §4: run the engine's built JavaScript on the shared Node and make `whisper-cuda` an optional download with a checksum. Measure before and after | the package check finds one Node; filler detection still finds its runtime | `installation/desktop.md` | H R E |
| `shortcuts` | S, Sonnet | `web/keys.ts`, `web/timeline/{keyboard,shortcutGroups}.ts`, `web/components/timeline/ShortcutsSheet.svelte` | Change shortcuts, presets for Final Cut and Resolve keys, conflicts shown, reset. Kept in the browser | a conflict is refused; typing in a field fires nothing | a paragraph for `timeline-and-transcript.md`, reported to `adjustment-clips` | S |

### Wave 7: nested timelines, slow motion, hearing

| Lane | Size, model | Files | Changes | Red first | Docs | Std |
| --- | --- | --- | --- | --- | --- | --- |
| `compound-clips` | L, Opus, high; engine lane `ocr/compound-clips` | Scarlet schema, ops, `graph.ts`, interchange; here `web/timeline/compound.ts`, `web/components/timeline/CompoundClip.svelte` | A clip that holds a small timeline: make, open, take apart. One level deep in the first version. A short design note is approved before code | take apart gives back the original; sound and picture stay in sync; exports flatten it | `user-guide/timeline-and-transcript.md` | E S |
| `smooth-motion` (contract owner) | M, Sonnet | `suite/smooth.rs`, `server/wire/smooth.rs`, `web/components/inspector/SpeedGroup.svelte`, `openapi.json` | Smooth slow motion as a job: FFmpeg `minterpolate` makes an in-between copy of the used part only, then proposes the swap. Needs no Scarlet patch. RIFE is left out: its last push was January 2024 | 30 fps at quarter speed gives true in-between frames; 60 s at most per job; cancel cleans up | a paragraph reported to `compound-clips` | R A S V |
| `hearing` (D5) | M, Opus; engine lane `ocr/hearing` | Scarlet `packages/shared/src/capabilities.ts`, `apps/agent/src/providers.ts`; here `engine/providers/config.rs` | AI media 9: a local model declared as hearing audio gets `listen`, so "watch and listen" becomes possible in the web build | sound goes only to the declared model; without one the skill says it cannot listen | `ai-providers/overview.md` | E R P |

### Wave 8: AI masks

**`ai-masks`** (L, Opus, high; contract owner; waits for D6 **and** a suite service that returns masks). OpenProcessor uses SAM 3 inside, but its API has no route that returns a mask.

- **Files:** `suite/masks.rs`, `server/wire/masks.rs`, `web/components/inspector/MaskGroup.svelte`, `openapi.json` and generated types.
- **Changes:** the page sends a click or a word and a time range; a job gets the mask, imports it as video with alpha, and proposes it. The same track drives reframing on a subject.
- **Red first:** wiremock job, cancel, hidden people refused. **Docs:** `user-guide/masks.md` (new). **Standards:** R, A, S, P, V.

### Any gap between waves: `pin-2` (M, Opus)

Runs **alone**, when at least #1908 and #1909 have merged upstream. Repeat the `pin` lane's steps: merge the tag into the fixes branch, Scarlet's tests, `export_patches.sh`, `prepare.sh`, contract tests, the wave 0 checks by hand. Watch #1894, which touches `effects.ts`, `graph.ts` and `segmentKey.ts` as patches 0008 and 0013 do. Drop any patch upstream now covers. Do it before `adjustment-clips` if possible: that lane changes the same files.

### Owner-attended: desktop packages (D9)

06 §5: `scripts/build_desktop.sh` on a Mac and `build_desktop.ps1` on a Windows machine, following `docs/release/desktop_checklist.md`. A person installs and drives each. No heavy model work runs on either machine. Best after `desktop-slim`; possible after wave 4.

## 6. Ledger

"Free" means it arrives with the engine and needs only the wave 0 check. "Excluded" always has its reason; §7 gathers them.

### 6.1 Setup

| ID | Finding | Lane |
| --- | --- | --- |
| H1 | a Claude Code update stops the app | `fixes` |
| H2 | `~/Videos` becomes a folder named `~` | `fixes` |
| H3 | `prepare.sh` fails under 8 CPUs | `fixes` |
| M1 | update inside the folder makes a second install | `fixes` |
| M2 | plain `docker compose` asks for `:dev` | `fixes` |
| M3 | `update` keeps an old image | `setup-rest` |
| M4 | no check of system or Compose version | `setup-rest` |
| M5 | short password accepted | `fixes` |
| M6 | gate compose file missing from the install | `setup-rest` |
| M7 | a failed start says nothing useful | `setup-rest` |
| M8 | pages say nothing is released | `fixes` |
| M9 | minimum Linux version not stated | `fixes` |
| M10 | desktop build reuses old `node_modules` | `setup-rest` |
| L1 | GPU detection can miss | `setup-rest` |
| L2 | no hint about the NVIDIA toolkit | `setup-rest` |
| L3 | GPU file never removed | `setup-rest` |
| L4 | `--new-password` can do nothing | `setup-rest` |
| L5 | exported variables stored | `setup-rest` |
| L6 | restore with a relative path | `setup-rest` |
| L7 | backups lack version and space check | `setup-rest` |
| L8 | docs say Enter pulls the image | `setup-rest` |
| L9 | macOS build on older systems | `setup-rest` |
| L10 | CONTRIBUTING omits the page build | `setup-rest` |
| L11 | rootless Docker and SELinux | `setup-rest` |
| TS1 | no test: H2, H1, M1, M5 | `fixes`, in the same commit as each fix |
| TS2 | no test: plain `docker compose` (M2), run inside the install folder on a real stack | `test-stack` |
| TS3 | nothing run on macOS, WSL or arm64 | excluded: needs the hardware; M4 refuses or warns |

### 6.2 Rust

| ID | Finding | Lane |
| --- | --- | --- |
| R1 | read guard written where Claude Code does not look | `fixes` |
| R2 | stop waits without a bound | `fixes` |
| R3 | temporary files never swept | `rust-jobs` |
| R4 | `submit` leaks a queue place | `fixes` |
| R5 | cancelled pull loses its record | `rust-jobs` |
| R6 | failed provider save is kept | `fixes` |
| R7 | full queue has the wrong status | `rust-jobs` |
| R8 | cancel can overwrite a finished job | `rust-jobs` |
| R9 | failed `finish_job` only logged | `rust-jobs` |
| R10 | desktop sign-in is not the owner's own | `rust-engine` |
| R11 | generated file orphaned | `rust-jobs` |
| R12 | two takes marked as chosen | `rust-jobs` |
| R13 | import guard misses `sources` | `rust-engine` |
| R14 | desktop database readable by others | `rust-engine` |
| R15 | transcription not retried | `rust-engine` |
| R16 | engine port fixed after the first start | `rust-engine` |
| R17 | stop not seen while the host connects | `rust-engine` |
| R18 | a valid tool key fails on a full disk | `rust-engine` |
| R19 | provider test honours `HTTP_PROXY` | `rust-engine` |
| TR1 | no test: stop with a request in flight | `fixes` |
| TR2 | no test: Claude Code obeys the guard | `fixes`; one real run in the wave 0 gate |
| TR3 | no test: dropped submit, cancel against finish, failing finish | `fixes` (submit), `rust-jobs` (the rest) |
| TR4 | no test: job record after a cancelled pull | `rust-jobs` |
| TR5 | no test: `agent.json` not writable | `fixes` |
| TR6 | no test: status of a full queue | `rust-jobs` |
| TR7 | no test: start-up sweep | `rust-jobs` |
| TR8 | no test: takes over two pages | `rust-jobs` |
| TR9 | no test: other import guard keys | `rust-engine` |
| TR10 | no test: desktop file modes and config folder | `rust-engine` |
| TR11 | no test: `background.rs` | `rust-engine` |
| TR12 | no test: WebSocket limit | `rust-engine` |
| TR13 | no test: restart with the port taken | `rust-engine` |
| NR1 | import guard not traced for luts, kits, backups, media preferences | `rust-engine` |
| NR2 | files the review did not read closely (listed in `rust.md`) | the Opus review that closes wave 1 |

### 6.3 Web, MCP, skills and end-to-end tests

| ID | Finding | Lane |
| --- | --- | --- |
| W1 | proposed edits reported as in the cut | `fixes` |
| W2 | voice tools work on the wrong mix | `fixes` |
| W3 | changing mix bypasses the edit queue | `web-timeline` |
| W4 | reverse turns into forward after an edit | `web-player` |
| W5 | Insert adds an audio track each time | `web-timeline` |
| W6 | unmute loses the level | `web-timeline` |
| W7 | source monitor: Space and L after the end | `web-player` |
| W8 | SRT import drops and doubles captions | `web-timeline` |
| W9 | unsaved edits lost on close | `web-timeline` |
| W10 | undo can overtake an inspector edit | `web-timeline` |
| W11 | chat box discards typed text | `web-player` |
| W12 | clip drags ignore scrolling | `web-timeline` |
| W13 | vanished selection can cut the marked range | `web-timeline` |
| W14 | failed first timeline not retried | `web-timeline` |
| W15 | smaller error states (four) | `web-player` |
| TW1 | no test: reported state of voice, take and gap jobs | `fixes` |
| TW2 | no test: job ends after the mix changed; switch with a save in flight | `fixes`; `web-timeline` |
| TW3 | no test: reverse over a live edit | `web-player` |
| TW4 | no test: which track an Insert's sound takes | `web-timeline` |
| TW5 | no test: source transport after `ended` | `web-player` |
| TW6 | no unit tests: takes, gen queue, transcript store, chat store | `web-timeline` (takes), `web-player` (the rest) |
| TW7 | no test: inspector against undo; SRT without index | `web-timeline` |
| NW1 | settings components, `suite/pick.ts`, `player/stream.ts` not read closely | the Opus review that closes wave 1 |
| NW2 | accessibility and layout not checked | browser check that closes each wave, at desktop width and 430 px |
| TE1 | e2e flaky: `export.spec.ts:24`, `ERR_NETWORK_CHANGED` on four reads; host network change, cause not proven | `e2e-flaky` |
| TE2 | e2e flaky: `auth.spec.ts:12`, `POST /auth/logout` aborted; another request's redirect, or leaving before the answer ends | `e2e-flaky` |

### 6.4 AI media

| ID | Change or finding | Lane |
| --- | --- | --- |
| AI1 | media overview tool (A3) | `overview` |
| AI2 | keep library facts (A1) | `library-facts`; the summary line in `engine-media` |
| AI3 | highlights, spans, people, stacks (A2) | `library-facts` |
| AI4 | configure local models (B1) | `local-models`; per-provider value in `engine-media` |
| AI5 | fix the skills (A6, C1, C2) | `skills-results`, then `overview` for the new tools |
| AI6 | thumbnails in `find_moments` (A4) | `overview` |
| AI7 | keep speaker names (A5) | `engine-media`; the engine's reader has no speaker field, so the patch is needed |
| AI8 | return whole items (B2) | `skills-results` |
| AI9 | a way to hear | `hearing` (D5) |
| AI10 | portrait-aware sheets (C3) | `engine-media` |
| AI11 | helpers get our read-only tools | `engine-media` |
| AI12 | neighbouring shots for generation | `gen-frames` |
| AI13 | Haiku 5.5 compacts at 100,000 tokens (C4) | `local-models`; per-provider value in `engine-media` |
| B3 | inputs apply to every model of a server | `local-models` |
| AIm | measure before and after | gates E1 and E2 (D4) |

### 6.5 Next steps after 0.1.1 (`06_next_steps.md`)

| ID | Item | Lane |
| --- | --- | --- |
| N1a | Dependabot #2 (tokio, tracing, tungstenite, tonic) | `rust-engine` |
| N1b | Dependabot #3: `zod`, `@types/node` | `fixes` |
| N1c | Dependabot #3: MCP SDK 1.32.3 | `skills-results` |
| N2 | suite clients respect proxies | `rust-engine` |
| N3 | measure the final join | wave 1 round; `batch-export` if it is long |
| N4 | smaller desktop package | `desktop-slim` |
| N5 | macOS and Windows builds | owner-attended session (D9) |
| N6 | direct play of an untouched clip | `direct-play` |
| N7a | page `/changes` | `engine-media` |
| N7b | repeated timeline reads | `web-timeline` |
| N7c | macOS native renderer: blur at preview size | excluded: needs a Mac to build and check. Do it in the D9 session if previews there look slow |
| N7d | two flaky Scarlet tests | `test-stack` confirms: upstream loosened both |
| N8 | upstream pull requests of our fixes | excluded until the owner says yes to each (D10) |
| N9a | LTX-2 licence | D7 |
| N9b | OpenProcessor write access | D2, `op-write` |
| N9c | confirmed people | excluded: OpenProcessor must send the flag first |

### 6.6 Upstream: merged since our pin

All arrive with `pin`. The last column says what is still ours to do.

| PR | What | Lane or check |
| --- | --- | --- |
| #1848 | crash and freeze on recordings of about two hours | `pin`, free; gate check |
| #1845 | freeze on keep, reject, adjust | `pin`, free; gate check |
| #1785 | dialogue cuts leave slivers | `pin`, free |
| #1788, #1822 | "Before" previews drift or go black; graphics timing | `pin`, free; gate check |
| #1857 | mixes' previews, camera moves, encoder fallback | `pin`, free |
| #1768 | iPhone HDR stills match playback | `pin`, free; keep it when merging 0008 and 0013 |
| #1784 | to-do markers stay in review | `pin`, free |
| #1837 | one empty skill stopped all skills | `pin`, free |
| #1842 | repeated helper checks at the limit | `pin`, free |
| #1899 | thin lines in limited colour corrections | `pin`, free; check the desktop's FFmpeg version |
| #1835, #1850, #1885, #1895, #1901 | long edits: sound in parts, joins in the engine | `pin`, free; measured under N3 |
| #1896, #1897 | speed ramps with sound; moving masks | `pin`, free |
| #1773, #1851 | web lookups do not block; frames read once | `pin`, free |
| #1797, #1799 | idle helpers unload; background work backs off | `pin`, free |
| #1783, #1829, #1777 | Double-check by a second model | `pin` (switch and Review row); used by `reel-check` |
| #1880 | finished parts reach the timeline early | `pin`, free |
| #1853 | closing check reports hard-to-read graphics | `pin`, free |
| #1888 | camera moves checked against words | `pin`, free |
| #1898, #1902 | skills rewritten | `pin`; our `highlight-reel` copy is redone in `skills-results` |
| #1798 | switch off background preparation | `e2e-flaky` (e2e stack), `test-stack` (other tiers) |
| GHSA-722p-j5q4-6p56 | a graphic could read local files | already fixed in our pin |
| #1824 | linked computers tightened | arrives with `pin`; feature excluded, plan §6 "Never" |
| other merged PRs | updater, macOS-only speed, Settings screens, CI | arrive with `pin`; no page work, because we do not use those parts |

### 6.7 Upstream: open or closed items

| Item | What | Lane or reason |
| --- | --- | --- |
| #1787 | edit from the transcript | restore words in `pin`, reorder in `transcript-edit` |
| #1894 | colour-range grades five times sooner | `pin-2` once merged |
| #1908, #1909 | reuse previews and analysis across projects | `pin-2` once merged |
| #1910 | first watch clips lost after start | `pin-2` once merged |
| #1911 | keep previews when only file times changed (opened after the survey) | `pin-2` once merged; useful for a NAS |
| #1548 | 360° reframing | excluded: unmerged and conflicts with their `main` (D8) |
| #1645 | VA-API, Vulkan Whisper, Fedora | excluded: unmerged, conflicts, overlaps patches 0009 and 0010 (D8) |
| #1772, #1771 | Codex makes images | excluded: unmerged and conflicting; Hearth already does this |
| #1690 | Immich albums | excluded: OpenProcessor is the library; its review-before-import idea is in `make-page` |
| #1778, #1699 | Google Photos | excluded: plan §6 rules out cloud drives |
| #1883 | a test of theirs | excluded: nothing for us; comes with a later pin |
| #1906 | memory in their Settings page | excluded: their React page, which we do not ship |
| #1382 | WinGet | excluded: their installer |
| #1705 | export several mixes with a report | `batch-export` |
| multicam tools | sync, analyse, switch | `quick-actions` (button), `multicam` (viewer) |
| #1723 | free music, sound and clips online | `quick-actions` |
| `learn_*`, style guides | learn a style from videos | `styles-page` |
| #803 | keyed crop and rotation, animated masks, bezier | `keyframe-curves` |
| video scopes | none on the page | `scopes` (D1) |

### 6.8 Features against Final Cut and Resolve

| Feature | Lane or reason |
| --- | --- |
| Highlight reel from a prompt | `make-page`, `reel-check`, with `library-facts`, `overview`, `reel-music` |
| Ranked good moments; object and action search | `library-facts` |
| Search in project media that is not in the library | `library-facts` measures it; full search through `op-write` (D2) |
| Beat detection for the editor | `timeline-beats` |
| Music chosen; music fitted to a length | `reel-music`; `music-fit` |
| Rough cut from a script | `quick-actions` |
| Silence, filler and retake removal | already there |
| Clips from a long video; chapters | `quick-actions` |
| Shot-change detection | `timeline-beats`, on the engine's route |
| Auto reframe | faces and speakers already there; other subjects in `ai-masks` |
| Multicam by speaker; viewer | `quick-actions`; `multicam` |
| B-roll, voice-over, generated picture and video | already there |
| Laughter, applause, tone cues; linking by hand | `cues-send` |
| Social presets; safe zones | `batch-export`; `title-tool` |
| Upload to YouTube and others | excluded: plan §6 "Never" |
| Add from the library to an open project | `media-bin` |
| Title tool with templates | `title-tool` |
| Adjustment clips; compound clips | `adjustment-clips`; `compound-clips` |
| Keyframe curve editor; two-up trim view | `keyframe-curves`; `trim-view` |
| Replace, fit to fill | `timeline-beats` |
| Bins, ratings, keywords | `library-facts` (store), `media-bin` (page) |
| Custom shortcuts | `shortcuts` |
| Direct play of an untouched clip | `direct-play` |
| Wheels, curves, qualifier, windows; copy a grade, stills | `color-panel` (D1) |
| Scopes | `scopes` (D1) |
| Shot match | already there |
| AI masks of people and objects | `ai-masks` (D6) |
| Object removal, relight, depth, face tools | excluded: no suite service, low value |
| Node graph, OpenFX, tracking panels | excluded: plan §6 "Never" |
| Smooth slow motion | `smooth-motion` |
| Noise clean-up, isolate a sound | already written; check live once OpenTranscribe releases its audio engine |
| Meters; automatic mix | `meters`; `quick-actions` |
| HDR mastering | excluded: large, low value |
| Batch export of all mixes | `batch-export` |
| FCPXML import | `fcpxml-import` |
| Collaboration | excluded: one-owner app, large |
| Memory import loses its music | `reel-music` |
| Two outdated texts (`family-film`, `find_moments`) | `skills-results` |
| Text-only local models cannot pick shots | `library-facts` (facts and scores as text), `local-models` |
| Projects and reels from Open WebUI | `ow-tools` |
| Reels never judged (G1, G2) | gates E1 and E2 |

## 7. Excluded, in one place

- **Waiting for upstream:** #1548, #1645, #1772 and #1771. Re-check at each pin move. (#1894, #1908, #1909, #1910 and #1911 are not excluded: they are `pin-2`.)
- **Waiting for another project or for hardware:** confirmed people, the macOS renderer, a run on macOS, WSL or arm64. `ai-masks` is planned, but cannot start before a mask service exists.
- **Plan §6 "Never":** YouTube and Drive uploads, Google Photos, linked computers, node compositing, plugins.
- **Not ours:** #1883, #1906, #1382, Scarlet's updater and Settings screens.
- **We already have another way:** Immich (OpenProcessor), Codex images (Hearth).
- **Large for little value here:** HDR mastering, collaboration, object removal, relight and face tools.
- **Waiting for a yes:** upstream pull requests of our own fixes.

## 8. Sources, and what is not verified

Read on 2026-12-26 for this plan:

- Claude vision, sizes and limits: <https://platform.claude.com/docs/en/build-with-claude/vision>
- Claude Code windows and compaction: <https://code.claude.com/docs/en/model-config>
- Claude Code settings order and managed settings: <https://code.claude.com/docs/en/settings>, <https://code.claude.com/docs/en/managed-settings>
- MCP result limits and pictures: <https://code.claude.com/docs/en/mcp>
- reqwest 0.13.5, system proxies on by default: <https://docs.rs/reqwest/0.13.5/reqwest/>
- Web Audio `AnalyserNode`, which leaves the sound unchanged: <https://developer.mozilla.org/en-US/docs/Web/API/AnalyserNode>
- SAM licence: <https://github.com/facebookresearch/sam3/blob/main/LICENSE>
- FFmpeg `waveform`, `vectorscope`, `histogram`, `minterpolate`: options from `ffmpeg -h filter=<name>` on the development host. The manual is <https://ffmpeg.org/ffmpeg-filters.html>; each lane reads its filter's section, and those of `tile`, `blurdetect` and `ebur128`, before starting.
- Scarlet `v0.1.1666` source and open pull requests; OpenProcessor's committed `curation.json`; Hearth's gateway route.

Not verified:

- No lane's design was tried. "The engine has it" means its route or operation is in the source.
- Neither end-to-end cause is proven. The code allows both explanations of TE2, and the trace was not opened. For TE1 the kernel log fits in time, but other tests passed while interfaces changed too.
- The FFmpeg in our image and in the desktop packages was not checked for these filters.
- OpenProcessor's running server, its music library and the scope of its write routes were not checked.
- Lanes in waves 5 to 8 name files as they are today. Check each card's file list against the tree when its wave starts.
- Sizes are judgement, not measurement.
