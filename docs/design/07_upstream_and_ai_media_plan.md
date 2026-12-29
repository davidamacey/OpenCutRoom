# Plan: upstream Scarlet, AI media, every review fix, and the features still missing

**Status (2026-12-28):** the lanes of waves 1 to 8 are built and released (0.2.0 to 0.4.0), except: `desktop-slim` (not built), `direct-play` (closed, [plan 14](14_direct_play_plan.md)) and `mask-service` (dropped, [plan 12](12_ai_masks_plan.md)). Not done: `pin-2` and the desktop session. No result of gates E1, E2 and M is recorded in this folder. A record.

Version 4, 2026-12-26. The owner's instruction: implement **all** upstream Scarlet features and **all** bugs and fixes found in the review.

**New in version 4 (owner, same day):** AI masks are wanted and use OpenProcessor's segmentation, with a labelled prototype until that is released (wave 8). We may build and run our own OpenTranscribe engine container for tests (gate S). `op-write` moves to wave 3. Waves 5 to 8 are built too, after wave 4.

**Version 3 (owner, same day):** D1 to D5 are decided (§2). All audio work goes to the **OpenTranscribe engine** and all picture and library work to **OpenProcessor**; §4 says what each offers today and who fills the gaps.

Written from the code at `0e353ad` (0.1.1, Scarlet v0.1.1538 plus 13 patches), Scarlet at `v0.1.1666`, and six review reports in `.claude/work/review-2026-12-26/` (local, not committed): `setup.md`, `rust.md`, `web.md`, `upstream.md`, `features.md`, `ai-media.md`. The reports hold the evidence and line numbers; this file says who fixes what, in which order. No lane's design was built or run to write it.

Contents: §1 bottom line, §2 owner decisions, §3 waves, §4 the two services, §5 rules for every lane, §6 lane cards, §7 ledger, §8 what is excluded, §9 sources and what is not verified.

## 1. Bottom line

- **46 lanes in 8 waves**, after the two lanes already running, plus an owner-attended desktop session. Each wave ships alone and ends with one test round. **Waves 1 to 4 are 30 lanes.**
- **Sound is the part that waits for another project.** No released OpenTranscribe has the engine: v0.6.1 is the latest. Its v0.7.0 branch does transcripts and speakers; clean-up, separation, loudness and sound events are on a branch after it. Our lanes are written and tested against the contract, and gate S checks them live on an engine container of our own.
- **Pictures wait for nobody**, except masks. Released OpenProcessor v0.7.0 already has every read route waves 1 to 4 use. It cuts out objects in single pictures; nothing there follows one through a video yet, so wave 8 is built and tested on a prototype first.
- **Order:** finish the bugs (wave 1), measure the reels (gate E1), then connect the two services and give the assistant real knowledge of the footage (waves 2 and 3), the "Make a video" page (wave 4), the hand-editing tools (waves 3 to 5), and engine work last (waves 6 and 7).
- **Most "missing" features already sit in Scarlet's engine.** Multicam, colour wheels, titles, beats, shot cuts, folders and style learning have engine routes or operations today. Those lanes are mostly page work.
- `features.md` proposed new code for shot-cut detection and media folders. The engine already has both (`/media/:id/picture-cuts`, `/media/:id/organize`), so neither is built here.
- **The end-to-end suite is flaky at `0e353ad`.** Two runs, 51 of 52 each, a different test each time, both failing only in the console and network monitor. Lane `e2e-flaky` finds and fixes the causes first, because every later wave is judged by that suite. The published 0.1.1 passed its fresh install, with and without a GPU.

### Size

Sizes are my judgement of the output an agent has to write: S about 30,000 tokens, M about 80,000, L about 200,000. All 46 lanes are 3 S, 28 M and 15 L, about **5.3 million output tokens**: about 11 hours at an agent's writing speed one after another, or about 3.5 hours with each wave's lanes side by side. **Waves 1 to 4** are 2 S, 18 M and 10 L, about **3.5 million**: about 7 hours one after another, or under 2 hours side by side. Add one round per wave (the last took 17 minutes with a warm image cache). Not included, because nothing measured gives a basis: Rust and engine compile time, fix rounds, waiting for a decision or another project, and the owner's own viewing.

## 2. Owner decisions

**Decided on 2026-12-26:**

| # | Decision | Where |
| --- | --- | --- |
| D1 | **Hand colour grading: yes** (wheels, curves, qualifier, windows, scopes). Node compositing and plugins stay under "Never". The first commit of `color-panel` changes `00_plan.md` §1 and §6 | `color-panel`, `scopes` |
| D2 | **Writing to OpenProcessor: yes**, with a key made only for this, and only when the editor presses the button. The key needs `library.write` and `curation.write`, plus `upload` if files are sent through the upload route. The read key keeps `library.read` and `curation.read` | `op-write` (wave 3), its buttons in `make-page` |
| D3 | **One approval of the whole pick list is enough.** The list shows every item, and any can be removed first | `make-page` |
| D4 | **Spend for the reel measurements: yes**, on sets the owner chooses. It also settles gates G1 and G2. The estimate is $1 to $1.50 a run (`ai-media.md` §4, not measured) | gates E1, E2 |
| D5 | **All audio processing uses the OpenTranscribe engine.** This replaces the local hearing model: the assistant learns about sound from text facts the engine measured, so no model gets the sound itself. **Pictures and library knowledge come from OpenProcessor** | `audio-engine`, `sound-facts`, `library-facts`, `suite-setup` |
| D6 | **AI masks: yes, through OpenProcessor's segmentation.** A prototype service is allowed for tests until theirs is released. No SAM weights are committed, put in an image or shipped by us | wave 8 |

**Still open.** None blocks waves 1 to 4:

| # | Question | Recommendation | Blocks |
| --- | --- | --- | --- |
| D7 | **LTX-2 weights licence**, clause 20 (06 §9) | Leave as is: home use only, not promoted | nothing here |
| D8 | **Unmerged upstream pull requests** (360° reframing, VA-API and Vulkan, five speed fixes): wait, or carry them as our own patches? | **Wait.** `pin-2` takes each one once merged. #1548 and #1645 conflict with Scarlet's own `main` | `pin-2` |
| D9 | **macOS and Windows packages:** someone must install and drive each on its own system | One attended session after wave 4, unsigned, and say so | desktop session |
| D10 | **Offer our Scarlet fixes upstream?** | One at a time, asked each time. Start with `ocr/preview-blur`, then the portrait contact sheet | nothing here |

**Confirmed people** (06 §9, audit U-2) no longer waits for OpenProcessor when the item is a video: `videos/{id}/face_tracks` gives each track a state, `confirmed` among them. `library-facts` uses it. The short people lists of a video and of a photo, and the library's person list, carry no state, so a name from there is never sent to the model: the signed-in user may see it on the page, the assistant gets confirmed names only and has no `list_people` tool or people filter in `find_moments`.

## 3. Waves

```text
wave 0  pin, fixes                                                              (running)
wave 1  e2e-flaky (merged first)  setup-rest  rust-jobs*  rust-engine  web-timeline  web-player
        skills-results  test-stack
gate E1 baseline reels on the new engine (coordinator and owner, D4)
wave 2  audio-engine  suite-setup*  library-facts  engine-media  quick-actions  timeline-beats
        transcript-edit
gate S  both services live, set up from nothing (coordinator and owner)
wave 3  sound-facts  overview  reel-music  op-write  local-models*  media-bin  color-panel
        multicam
wave 4  make-page  reel-check  batch-export*  scopes  title-tool  ow-tools  gen-frames
gate E2 the E1 sets again; the owner compares old and new blind
wave 5  keyframe-curves  trim-view  meters  music-fit  styles-page  direct-play
wave 6  adjustment-clips  fcpxml-import  desktop-slim  shortcuts
wave 7  compound-clips  smooth-motion*
wave 8  matte-engine  mask-service  ai-masks*
gate M  masks end to end on the prototype; again on OpenProcessor when it has the route
any gap pin-2 (alone, once the upstream pull requests merge)
```

`*` marks the wave's **contract owner** (§5). A lane that waits for a decision is dropped from its wave, not the wave from the plan; it joins a later wave whose files it does not touch.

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

### Gate S: both services, live

After wave 2 merges. The coordinator runs it. The owner allowed (2026-12-26) building and running **our own** OpenTranscribe engine container for this, on GPU 0.

**Before anything starts:**

- **Book it over relay.** The host's coordination file gives GPU 0 to OpenProcessor and says cross-use is asked for by message. Tell OpenProcessor (card, memory, start, end) and OpenTranscribe (image, commit, build). OpenProcessor had no session online when this was written; if nobody answers, the owner's word stands, but check that no process of theirs is on the card and stop at once when they ask.
- Read the load and the lock file. An image build is a heavy run: take the shared lock, `nice -n 19`, at most 8 build jobs, one line in the overlap file, removed afterwards.
- The disk was at 84% with a clean-up limit of 85%. Check free space before a build or a model download, and stop at 85%.

**The image, cheapest first:**

1. `davidamacey/opentranscribe-engine:v0.7.0` is already on this host (commit `a62ca00c34`): enough for words and speakers.
2. For clean-up, separation, loudness and sound facts, ask OpenTranscribe which local image matches which commit of `next/audio-engine`, and use it by image id. The test images there carry no commit label, so do not guess.
3. Otherwise build it: `git archive` of the pinned commit into `.claude/tmp/gate-s/`, then `docker build -f engine/Dockerfile.prod` with `ENGINE_BUILD_JOBS=8`, `FFMPEG_MAKE_JOBS=8` and a target cache id of our own, tagged `opencutroom-test/ot-engine:<commit>`. Never build in their checkout, use their cache id or push the image.

**The container** is `suite-setup`'s own `docker-compose.engine.yml`, so the gate tests what users get. Compose project `opencutroom-gate-s`, GPU 0 by its UUID, a memory limit, internal network, no published port, our own secret, scratch folder, model folder and volumes. Models: copy only the sets needed from OpenTranscribe's store after they agree (it is 74 GB; never mount it writable), or download them with the engine's own `models pull`. The owner accepts a gated licence (SAM Audio) before its download; without that, separation is reported as not tried.

**Never:** start, stop, restart, retag or join a container, network or volume of another project, `otfresh-*` included; prune anything; reset a card.

**The checks.** Every wait has a limit.

1. **From nothing:** a fresh install in its own folder, project name and port. `./setup-opencutroom.sh` finds or starts each service, stores each secret without printing it, and `./opencutroom.sh health` names every ability as ready, or missing with the reason.
2. **OpenProcessor:** search, one video's highlight and face tracks, a thumbnail and one pull, with a read key the owner makes. A key without `library.read` is named as such.
3. **Engine:** a short two-speaker recording gives words, word times and two speakers. On the audio branch also: loudness, noise, laughter, clean-up and separation, each with its model installed. Use recordings made for the test, not family footage.
4. **Busy:** two jobs at once and one cancel. The page stays usable, the engine drops the cancelled job, and no scratch file is left.
5. **Absent:** stop our own engine container, and give a wrong address for OpenProcessor. The editor opens, cuts and exports; each feature that needs the service says why it is off; it comes back by itself within a minute of the service returning.
6. **Clean up:** `docker compose -p opencutroom-gate-s down -v`, remove our image and `.claude/tmp/gate-s/`, tell both projects the card is free. Keep the copied models only if wave 3 follows at once.
7. Write image, commit, versions, times and peak memory into `06_next_steps.md`. What could not be tried is listed there as not verified.

Run it again, steps 3 and 4 only, after wave 3 for `sound-facts`. If the card is not free, do steps 1, 2 and 5 and leave the rest open in 06; wave 3 does not wait.

### Gate M: masks, end to end

After wave 8 merges, on GPU 0, booked and cleaned up like gate S, compose project `opencutroom-gate-m`. On three clips (one person walking, two people crossing, an object leaving and coming back): click, get the mask, correct it with a second click, cut the person out over another clip, blur the background, follow the person in 9:16, export, and look at the edges frame by frame at two cuts. Record seconds per second of film and peak memory. Repeat it on OpenProcessor's own route when it exists; only then is the "prototype" label removed.

### Gates E1 and E2: are the reels good?

Not a coding lane. Three sets the owner picks (a trip, a party, a talking video), one fixed prompt each, same model and effort, three runs. Record tokens per step from Scarlet's run log, minutes, cost, calls before the first proposal, and the owner's keep or reject with a reason. Results go in `.claude/work/`, because they describe private footage. E2 repeats E1 after wave 4; the target is about 25% less context at the end, a first look in two calls or fewer, and the owner preferring the new reel.

### Measurement for 06 §3 (the final join)

During the wave 1 round, on the new pin: render a two-hour 4K timeline on the CPU and time the step from 0.97 to done. Upstream #1835, #1850, #1885, #1895 and #1901 change this path, so an older number would not count. Under 10 minutes: close the item with the number in 06. Otherwise `batch-export` (wave 4) gives the join its own window in `film.rs`.

## 4. The two services: what they offer today, and who does what

Read from the code and contracts on 2026-12-26. Nothing was called with a key.

### State

| | OpenTranscribe engine | OpenProcessor |
| --- | --- | --- |
| Released | v0.6.1, **without the engine** | **v0.7.0**, images published |
| Next | `release/v0.7.0`: transcripts, word times, speakers, word alignment. Not tagged; this host has local images only | v0.8.0 on `int/v080`, not tagged. Keeps every route we use; adds stills, a smile filter, and boxes for faces or plates to blur |
| After that | `next/audio-engine`, planned as v0.8.0: clean-up, separation, loudness, sound events, noise, delivery, named clients | |
| Running on this host | none for us. The main stack has no engine container; the only engine belongs to a test stack | a 0.8.0 example stack, on a network our live app is on |
| How we talk to it (0.1.1) | words: `POST /v1/audio/transcriptions`, one call per window of sound; clean-up and separation: gRPC with hand-written messages, whose field numbers match the branch | `/curation/projects/{project}/library/*` with an `op_` key, reading only, and `ingest/bulk` for a finished film |
| What our setup does | offers to join one network named `open-suite`, which does not exist here. It finds no service, stores no key and tests nothing | the same |

Settings shows a service as reachable for **any** HTTP answer, a 401 or 404 included. So today a wrong key, a missing model and a missing folder all look fine until the feature fails. `suite-setup` replaces that.

### Every audio path

"0.7" and "0.8" are the engine branches above. All go through one client (`audio-engine`).

| Need | Who does it | In our lanes |
| --- | --- | --- |
| Transcript, word times | engine 0.7: the HTTP route with the internal secret. As a named client: `JobsService.Submit`, 0.8, because named clients may not use the HTTP routes | works in code today; `audio-engine` adds `Submit` |
| Better word times (English) | engine: `jobs.align`, or `MediaService.Align` for a span | `audio-engine`, asked for when offered |
| Speakers | engine: one job for the **whole** recording. An empty external transcript makes it a speakers-only job, so nothing is transcribed twice. Labels from windowed calls do not agree with each other and are never used | `audio-engine`, with a Scarlet route from `engine-media` |
| Clean-up | engine 0.8: `MediaService.Denoise` | written; `audio-engine` moves it to the shared client |
| Isolate or remove a sound | engine 0.8: `MediaService.Separate` (SAM Audio: the owner accepts its licence before the download) | the same |
| Loudness of a file | engine 0.8: `MediaService.Loudness` | `sound-facts` |
| Loudness of the finished mix | Scarlet `mix_loudness`: only Scarlet has the mix | exists |
| Silence and pauses | Scarlet's silence tools, from the engine's word times. The engine has no silence list; its noise and delivery facts add to it | exists; `sound-facts` |
| Filler words, retakes | Scarlet, from the same words | exists |
| Laughter | engine 0.8: `analysis.events`, experimental | `sound-facts` |
| Applause, cheering, other named sounds | **gap in `events`:** the engine names only laughter today, though its model scores more. `analysis.sound_spans` finds up to 16 sounds given in words, when that model is installed. OpenTranscribe has to measure and name more events | `sound-facts` uses `sound_spans` |
| Loud moments, noise level, pace, emphasis | engine 0.8: `analysis.noise` and `analysis.delivery`, plain measurement without a model | `sound-facts` |
| Emotion | engine 0.8: `analysis.affect`, experimental. **Off** unless the owner switches it on | `sound-facts` |
| Beats and tempo | **gap in the engine, nobody has to fill it:** Scarlet's `music-beats` does it, and OpenProcessor gives a library track's tempo | `timeline-beats`, `reel-music`, `reel-check` |
| Live level meters | the browser's Web Audio | `meters` (wave 5) |
| Narration | OpenSpeakers | exists |

### Every picture path

| Need | OpenProcessor route (under `library/` unless said) | In our lanes |
| --- | --- | --- |
| Best stretch of a video, objects, captions | `videos/{id}` | `library-facts` |
| Where something happens | `videos/{id}/moments?q=` and `search` | `library-facts` |
| Who is where, confirmed or not | `videos/{id}/people`, `videos/{id}/face_tracks` | `library-facts` |
| Filters: person, place, date, object, quality, picks | `search`; a sentence to filters: `search/understand` | `library-facts`, `make-page` |
| Near copies | `stacks` | `library-facts`, `reel-check` |
| Pictures for contact sheets | `images/{id}/thumbnail` (project route); `videos/{id}/storyboard.vtt` and its sheets | `overview` |
| Memories, their song, spare candidates | `memories`, `memories/{id}/music/suggested`, `memories/{id}/candidates` | `reel-music`, `make-page` |
| Music with mood, tempo, licence | `music`, `music/{id}/audio` | `reel-music` |
| Memory from a sentence; footage sent in for analysis | `memories/from_prompt`, `videos/analyse`, `ingest/bulk` | `op-write` (wave 3, D2) |
| Footage that is **not** in the library | no route takes a loose file without adding it. With `op-write` the editor can send it in; until they do, Scarlet's `picture-cuts` and `faces` and FFmpeg `blurdetect` give basic facts | `library-facts` |
| Masks of people and objects in a video | **gap, being built there:** single pictures only today (see "Segmentation" below) | wave 8: `ai-masks`, on `mask-service` until then |
| Edited and generated pictures | not OpenProcessor's work: the engine renders, Hearth generates | exists |

Two rules for its answers. A tile with boxes to blur, or whose boxes are pending (v0.8.0), is never sent to a model as a picture. A field that only v0.8.0 has is optional, so v0.7.0 keeps working.

### Segmentation in OpenProcessor

| Piece | State on 2026-12-26 |
| --- | --- |
| Segmenter service, v0.7.0 | released: SAM 3 on PyTorch, text prompts on one picture |
| Segmenter service, `int/v080` | rewritten in Rust on the `sam3rs` library (0.4.0, Apache-2.0); needs a card with compute capability 8.0 or newer. `POST /segment` and `/segment/prompts`: one picture, text prompts, boxes and one outline each. Internal: no published route, no sign-in. Not running here today |
| What the outline is | the **largest** outer contour, 256 points at most. Holes and separate parts are lost, so it is good enough to point at a thing, not to cut it out |
| Public API | outlines only on labelling items, and from `open_vocab/test`, a settings check for one stored or sent picture. We do not build on that one |
| Image engine, `int/engine-speed` | mask output for uploaded YOLO models: the reference is merged, its GPU kernel is written but not built, nothing is served |
| Next contract, draft `op.vision.v1` | has `SegmentPrompt` (picture, text only) and `AnalyzeVideo` without a mask task; both belong to its third phase |
| Following an object through a video | **not planned there in anything we found.** The library they already use can do it: clicks on one frame, then frame by frame, with constant memory |

So OpenProcessor's present plans would not give us video masks by themselves. The contract we need is in wave 8, and asking for it is item 6 below.

### What another project must deliver, in order

1. **OpenTranscribe:** tag v0.7.0 and publish the engine image. Without it nobody outside this host can get transcripts from the engine, and the web image has no other local transcriber.
2. **OpenTranscribe:** release `next/audio-engine` with `engine.proto` as a published file. Clean-up, separation, loudness and all sound facts wait for this.
3. **OpenTranscribe:** a named client `opencutroom` in its sharing flag, which today is wired for OpenAudio alone. Until then the client is added by hand, as its page describes, or we run our own engine container.
4. **OpenTranscribe, later:** more named sound events than laughter.
5. **OpenProcessor:** nothing blocks waves 1 to 4. Wanted later: the v0.8.0 tag and a state in its short people lists.
6. **OpenProcessor, for masks to leave the prototype:** the job route of wave 8 ("The contract") under its own sign-in and scopes; clicks and boxes as prompts beside text; tracking through a time range; full masks per frame, not one outline; frame times that match the file; cancel and a queue limit; the ability listed in its answer about itself, so we can tell when it is off.

Asking either project for this is the coordinator's or the owner's message to send. No lane edits their code.

## 5. Rules for every lane

Read first: `CLAUDE.md`, this section, your card, then the ledger rows with your lane's name and their evidence in the report. The common lane rules of `02_build_plan.md` §4 apply, with the tag now that of `engine/scarlet.pin`.

### Isolation

- Worktree `.claude/worktrees/<lane>`, branch `lane/<lane>`. Only the files your card names. Anything else goes in the hand-back.
- **Seam commit.** Before a wave starts the coordinator commits its shared lines, so no two lanes edit one file: `mod` lines in `lib.rs`, router merges in `app.rs` and `wire/mod.rs`, `register…` calls in `cutroom-mcp/src/server.ts`, mounts in `Editor.svelte`, `Player.svelte` and `ClipInspector.svelte`, sidebar entries in `docs-site/sidebars.ts`, each pointing at an empty module, component or page the lane then fills.
- **Contract owner.** Only the starred lane commits `openapi.json` and the generated types. Another lane may add Rust routes when no page of its own uses them in that wave; the coordinator regenerates at merge. The contract test runs at pre-push, so such a lane commits normally and reports it.
- `Cargo.toml` and lock files: only the lane whose card says so (`rust-engine` in wave 1, `audio-engine` in wave 2).
- **Migrations:** one lane per wave (`library-facts` in wave 2, `sound-facts` in wave 3).
- **The services are optional.** A lane that uses one tests three answers: present, absent, and present without the feature. The feature is then off with a reason; nothing waits, and the editor still opens, cuts and exports.
- `CHANGELOG.md`, `scripts/guards/tiers.toml`, `06_next_steps.md` and this file: the coordinator.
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
| P | privacy: place names not coordinates, confirmed people only to the model (a name without a state is not sent), library and service text marked untrusted, footage leaves only when picked | unit tests named in the card |
| V | every assistant change to the timeline is a proposal the editor keeps, revises or rejects; never `autoApprove` from Rust or MCP | a test that the request body has no `autoApprove` |
| E | Scarlet's own rules and tests, a header saying why the patch exists | Scarlet's tests, `export_patches.sh`, `check_copies.sh` |

Every lane also updates its `docs-site/docs/` pages in the same change, reports a test path that no tier covers, and cites the library pages it read.

**Models:** Sonnet for implementation, Opus where a mistake is expensive or the design is open. Effort `medium` unless the card says otherwise.

## 6. Lane cards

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
  - R14: data folder 0700 and databases 0600, on existing installs too. R15: retry OpenTranscribe with backoff while an address is set (`audio-engine` builds on this in wave 2, so keep the check in one function). R16: pick a new port after a failed start when the configured port was 0. R17: `select!` against shutdown. R18: log a failed "last used" and go on.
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
  - Our copy of `highlight-reel` starts from the **rewritten** upstream one (#1898, #1902) and replaces it by folder name (`engine/skills.rs`), with a header that names the source and tag. All our skills: sentence transcripts first and words only near a cut, batch sheets, 640 px checks, `find_moments`, `cues_get` and `music_beats` where they help, never "listen": no model hears the sound, and `sound-facts` adds the text facts in wave 3.
  - `family-film` and `find_moments` say that `pull_moments` brings a library item in.
  - Take `@modelcontextprotocol/sdk` 1.32.3 if it type-checks against `@scarlet/mcp`; otherwise hold it in `dependabot.yml` with the reason.
- **Red first:** every result over the limit parses as JSON and keeps `next_cursor`; the skill lint finds only tool names that exist at the new pin.
- **Docs:** `user-guide/editing-with-the-assistant.md`. **Standards:** P, V.

#### `test-stack` (S, Sonnet)

- **Goal:** #1798 for the other tiers, and the setup test gaps that need a stack.
- **Files:** `docker-compose.test.yml`, `scripts/test/`.
- **Changes:** `SCARLET_BACKGROUND_PREP=0` in the test stack. Fresh install also runs an update from inside the install folder, and a plain `docker compose` command. Confirm that Scarlet's two flaky tests (`chipWatch`, `nativeFrames`) are quiet at the new pin; if not, report which.
- **Red first:** the fresh-install cases fail on 0.1.1's scripts. **Docs:** none; report lines for `developer-guide/testing.md` to `e2e-flaky`. **Standards:** H.

### Wave 2: connect the services, know the footage, show what the engine has

Seam commit for this wave, beyond §5: the empty module `suite/audio/` with the type of a service's state (each ability: ready, or missing with a reason in words) and a stub that answers "not checked", so `suite-setup` can show what `audio-engine` fills in; and the settings fields for the engine's client name and secret file.

#### `audio-engine` (L, Opus, high; owns `Cargo.toml` and the Cargo lock files)

- **Goal:** one client for the OpenTranscribe engine, used by every audio feature; speakers that hold for the whole recording (A5).
- **Files:** `Cargo.toml`, both lock files, `suite/audio/` (new), `crates/cutroom-suite/{Cargo.toml,build.rs,proto/}`, `suite/voice/{audio_engine,proto,provider}.rs`, `engine/{transcribe,launch}.rs`, `server/transcription.rs`.
- **Changes:**
  - Copy `engine.proto` unchanged, with its source commit and licence noted, and generate the messages at build time with `tonic-prost-build` and `protox` (parses in pure Rust, so no `protoc`), at the versions the engine itself uses. Delete the hand-written `voice/proto.rs`. A check compares the copy with the pinned commit, as `check_copies.sh` does for Scarlet.
  - On connect read `AdminService.Capacity` and keep each feature with its reason. Clean-up, separation, loudness, alignment and jobs are each offered only when listed. Fall back to `/healthz` for an older engine.
  - Jobs: `Submit` with our own id, so a retry finds the same job, then `Get` and `Collect`. A busy answer waits as long as the engine says; cancel in the page cancels in the engine; every wait has a limit. Sound goes through the shared scratch folder and is removed afterwards.
  - Words: `cutroom transcribe` keeps the HTTP route when it has an address and the engine's own secret. With a named client it submits each window as a job, because named clients have no HTTP.
  - Speakers: when a recording's transcript is complete, one speakers-only job over the whole file, then the turns go to Scarlet through `engine-media`'s route. No engine, or a failed job, tells Scarlet to run its own analysis. On an engine reached over HTTP alone, one `diarize=true` call for the whole file does it.
- **Red first:** against a fake tonic server and wiremock: a missing feature is reported with its reason and never called; a busy answer is retried after the given time; a job id is reused on retry; cancel reaches the engine; the scratch file is gone after success, failure and cancel; speakers come from one call for a file that was transcribed in three windows; no engine means Scarlet's own analysis runs.
- **Not here:** a real engine. That is gate S.
- **Docs:** report lines for `integrations/suite.md` to `suite-setup`. `NOTICE` gets the proto's credit. **Standards:** R, A, P.

#### `suite-setup` (L, Opus, high; contract owner)

- **Goal:** both services work after setup without editing a file, and the app says plainly what is ready and what is not.
- **Files:** `setup-opencutroom.sh`, `opencutroom.sh`, `scripts/{common,suite}.sh`, `docker-compose.{suite,audio}.yml`, `docker-compose.{openprocessor,engine}.yml` (new), `.env.example`, `core/settings.rs`, `server/suite_check.rs`, `server/api/{status,settings}.rs`, `web/components/settings/`, `openapi.json` and generated types, `tests/shell/`.
- **Changes, setup:**
  - `scripts/suite.sh` looks for running services by Compose service label and image name, leaves out test stacks (`otfresh-*`), and shows what it found. It asks before it joins anything; not interactive, it needs `--openprocessor` or `--audio-engine`. It never starts, stops or changes another project's containers.
  - **OpenProcessor:** joins the network its API is on (each version and project names it differently), or takes a URL. Asks for the read key without showing it, says which two scopes it needs, and stores it as a secret file with mode 0600.
  - **Engine, three choices.** *Shared:* join `ot-engine-shared` as the client `opencutroom`, with its own secret and scratch folder. When the client does not exist yet, print the stanza to add, from the engine's own page. The engine's internal secret is never copied from another project. *Own:* `docker-compose.engine.yml` runs the engine beside us, modelled on OpenAudio's: internal network, no published port, read-only root, no capabilities, uid 1000, our scratch folder mounted read-only, models in their own folder, the engine's own health check, a card or the CPU. *None:* sound features stay off.
  - The own engine is offered only when `ENGINE_IMAGE` names an image that exists. `./opencutroom.sh engine-models` lists sizes and licences, asks before each download and records the acceptance; nothing gated or non-commercial is installed by default. Setup states the disk and card memory needed first.
  - The OpenProcessor **write key** is a second, optional setting and secret file, asked for separately and checked for `library.write` and `curation.write`. `op-write` uses it; without it nothing can write.
  - `./opencutroom.sh health` prints both services by ability. `backup` includes the secret files and leaves the models out.
- **Changes, app:** the status answer gives per service: address reached, key accepted, scopes, version, each ability with its reason, scratch folder writable here and readable there, models installed. The **Test** button runs the same check. States are "ready", "partly ready" and "off", each with one sentence that says what to do. Checks are cached for a minute, limited to five seconds, and never hold up the page. A service that returns is picked up without a restart.
- **Red first:** shell: found, not found, two found, test stack ignored, not interactive, key file mode, no secret in any output, every new Compose file in `STANDALONE_FILES`, `docker compose config` for each combination. Rust: 401, 403, 404 and a wrong service's answer are not "ready"; one missing feature is "partly ready". Web: each state shows its sentence.
- **Live step:** gate S (§3), run by the coordinator. The lane writes its checklist as `scripts/test/suite_live.sh`, which reads only and prints no secret.
- **Docs:** `integrations/suite.md` (one page per choice, what works without each service, a table of abilities), `installation/install.md`, `configuration/{compose-files,environment-variables}.md`, `operations/troubleshooting.md`. It says that the web image cannot transcribe by itself. **Standards:** H, R, A, S, P.

#### `library-facts` (L, Opus, high)

- **Goal:** AI media 2 and 3 (A1, A2), ranked moments, object, people, date, place and quality search.
- **Files:** `core/store/{migrations,suite_links}.rs`, `suite/op/{read,wire}.rs`, `suite/{privacy,pull,http,facts,shots,measure}.rs`, `server/wire/suite.rs`, `cutroom-mcp/src/{tools,libraryPullTools,factTools}.ts`, `skills/{family-film,highlight-reel,broll-from-library}/`.
- **Changes:**
  - Migration at the end of the list: caption, named people, place, date, original name and a 0 to 5 rating with keywords per media item. Items pulled before are filled in by a bounded job on first use.
  - Read OpenProcessor's `videos/{id}` (`highlight`, `objects`, trim, speech captions), `/people`, `/face_tracks`, `/moments` and stacks. A person is confirmed only when a face track says so. Write against the released v0.7.0 contract; a field only v0.8.0 has is optional. Serve `GET /api/projects/{pid}/media-facts` (paged) and `GET /api/projects/{pid}/shots` (ranked spans with score, reasons, people, objects, words; one per stack).
  - Files not in the library: a job measures them with FFmpeg `blurdetect` and Scarlet's `picture-cuts` and `faces` routes. Sound is left to `sound-facts`, so nothing measures loudness here. A clip with no analysis says so.
  - `/api/op/moments` and `find_moments` accept people, dates, place, favourite, quality and object class. A route over the library's `search/understand` returns a sentence's chips, for `make-page`. Tools `media_facts` and `shot_candidates`; the three skills call `media_facts` first.
  - `PUT` for rating and keywords; the page comes in `media-bin`.
- **Red first:** wiremock fixtures from the committed contract; coordinates and hidden people never pass; a suggested or merely assigned face is not called confirmed; the v0.7.0 and v0.8.0 answers both parse; each filter reaches the server; a stack gives one candidate; query-plan tests; the migration keeps old rows.
- **Docs:** `api-reference/routes.md`; lines for `integrations/suite.md` go to `suite-setup`. **Standards:** R, A, D, P.

#### `engine-media` (M, Opus; engine lane)

- **Goal:** AI media 10, 11, 7 and the per-provider half of 4 and 13; `/changes` paging (06 §7).
- **Branch:** `ocr/ai-media`. **Files in Scarlet:** `packages/render/src/inspection.ts`, `packages/shared/src/{capabilities,client}.ts`, `packages/mcp/src/analysis.ts`, `apps/server/src/services/recordingSpeakers.ts`, `apps/server/src/routes/{media,changes}.ts`, `apps/agent/src/providers.ts`. **Here:** nothing; `audio-engine` calls the new route.
- **Changes:** six narrow columns when most frames are portrait (both code paths that cap at three); `HELPER_TOOLS` takes more read-only names from the MCP server, so `find_moments`, `media_facts` and `cues_get` reach helpers; the project summary shows a media fact line when one is given; **speakers from outside:** `PUT /projects/:id/media/:mediaId/speaker-turns` takes the turns of a whole recording (`start`, `end`, `speaker` number, as `SpeakerTurn` has them), saves them where Scarlet's own analysis saves its result, under the same key, and labels the transcript again; `null` means "none are coming". With `SCARLET_SPEAKERS=external` Scarlet waits for that call, with a time limit, before it starts its own analysis. A speaker per transcript segment would be wrong: long recordings are read in windows, and each window numbers its speakers afresh; context and compaction size per provider; keyset paging for `/changes`.
- **Red first:** a 12-frame portrait sheet is about 622x410 and under 400 tokens by the published formula; saved turns label the transcript and Scarlet's own analysis does not run; `null` and the time limit both start it; turns for a file that has since changed are refused; page two of changes has no repeat.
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

### Wave 3: sound facts, first look, music, colour, cameras

#### `sound-facts` (M, Opus)

- **Goal:** the assistant knows what a recording sounds like, as text (AI media 9, D5), and laughter cues need no second upload.
- **Files:** `core/store/{migrations,sound_facts}.rs`, `suite/audio/facts.rs`, `suite/cues/`, `server/wire/sound.rs`, `cutroom-mcp/src/soundTools.ts`.
- **Changes:**
  - One job per recording through `audio-engine`: `events`, `noise` and `delivery` in the **same** job as the speakers, plus the file's loudness. Only what the engine lists is asked for. Results are kept by file, engine version and model, so a recording is analysed once.
  - `GET /api/projects/{pid}/sound-facts?media=&kind=&cursor=` and the tool `sound_facts`: a one-line summary per file (loudness, noise, who speaks how long), then ranked moments with start, end, kind and score: laughter, loud moments, long pauses, a voice that gets louder or faster. Small by default; detail is paged. A caveat goes with experimental kinds.
  - `sound_facts` with a phrase ("applause", "a dog barking") asks for `sound_spans` on the chosen files, at most 16 phrases, when the engine has that model.
  - The cues panel reads these facts first and OpenTranscribe's library only for files linked by hand. This replaces `cues-send` and §2.1 of `04_editing_cues_plan.md`.
  - Emotion is asked for only when `cues_emotion` is on. It stays off by default.
- **Red first:** recorded engine answers: a skipped part gives its reason and the rest still arrives; a second request sends no job; the summary of 40 files stays under 4,000 characters; an unknown kind is a 422; cues appear without a backend token; emotion is absent by default; query-plan test for the paging.
- **Docs:** `user-guide/editing-cues.md`; skill lines go to `overview`, which owns the skill files in this wave. **Standards:** R, A, D, P.

#### `overview` (M, Opus)

- **Goal:** AI media 1 and 6 (A3, A4): see all footage in one or two calls, and see search results before pulling them.
- **Files:** `suite/{sheet,overview}.rs`, `server/wire/overview.rs`, `cutroom-mcp/src/{overviewTools,tools}.ts`, `skills/{highlight-reel,family-film}/`.
- **Changes:** sheets of 12 cells mixing files, two or three frames each, taken from the best shot in `shots` or else at 20%, 50% and 80%. Rust fetches frames from Scarlet's frame route (4 at once) and tiles them with FFmpeg `tile` as JPEG. A library video that is not pulled yet uses OpenProcessor's own storyboard sheets and thumbnails, so nothing is downloaded or decoded twice. A tile with boxes to blur, or whose boxes are pending, is left out of what a model sees and named in words. Labels (media id, name, time) go in a text block before each picture, as the vision guide advises, not only into the pixels. Portrait files get their own narrow sheet. Both sides stay under 2,576 px, which also keeps them under the 3,000 px limit for requests of more than 20 pictures. `find_moments` adds one sheet of library thumbnails when the model takes pictures; a text-only model gets the facts instead. The two skills gain `sound_facts` lines from `sound-facts`.
- **Why sheets, not single pictures:** at 320x180 a cell costs about the same either way (84 tokens alone, 86 to 88 in a sheet). Sheets keep the picture count far under the 100 or 600 a request allows.
- **Red first:** 40 clips give 10 sheets or fewer; order and labels match; a text-only provider gets no picture; a tile that must be blurred is not in the sheet; the answer pages.
- **Docs:** `integrations/suite.md`, `user-guide/editing-with-the-assistant.md`. **Standards:** R, A, P.

#### `reel-music` (M, Sonnet)

- **Goal:** music for a reel without asking, and a memory that keeps its song.
- **Files:** `suite/{music,timeline}.rs`, `suite/op/{read,wire}.rs`, `server/wire/music.rs`, `cutroom-mcp/src/musicTools.ts`.
- **Changes:** list OpenProcessor's tracks (`music`) with tempo, mood and licence, starting with the memory's own suggestions (`music/suggested`); beats come from Scarlet once the track is in the project; a job copies one into the project, with licence and attribution kept with the media. `from_memory` lays the track at `start_s` with `gain_db` and fades. Tools `list_music` and `add_music`. An attribution licence puts a line in the closing card suggestion.
- **Red first:** a memory fixture gives an audio clip at the right place and level; a missing track gives a warning, not a failure; a `cc_by` track without attribution is refused.
- **Docs:** `user-guide/music.md` (new). **Standards:** R, A, P, V.

#### `op-write` (M, Opus)

- **Goal:** the server side of D2: a memory made from a sentence, and project footage sent to the library so OpenProcessor can search and analyse it.
- **Files:** `suite/op/write.rs`, `suite/memory_job.rs`, `server/wire/op_write.rs`. No page here: `make-page` adds the two buttons in wave 4, so this lane needs no generated type and leaves `openapi.json` to the coordinator.
- **Changes:**
  - `from_prompt` as a job that follows OpenProcessor's job and answers with the memory's id, for an instant first draft.
  - Sending footage: a file already inside a folder OpenProcessor reads is named by its path there; any other goes through the films folder both can see, as finished films do today, then `ingest/bulk` and `videos/analyse`. Its upload route takes photos, so it is not used for video. The job reports what is analysed and what is still waiting, and links each media item to its library id, so `library-facts` picks up the facts.
  - Only the write key is used, only for these calls. The assistant and Open WebUI get no tool for this.
- **Red first:** off without the write key, and the read key is never used in its place; no request leaves before the call from the page; a retry makes one memory and one library item; cancel stops the wait and says what was already sent; a file outside the allowed folders is refused; no name or path of the project goes along.
- **Docs:** lines for `integrations/suite.md` go to `overview`, which owns that page in this wave. **Standards:** R, A, P.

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

#### `color-panel` (L, Opus)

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

#### `batch-export` (M, Sonnet; contract owner)

- **Goal:** #1705, several mixes in one go with a quality report each; social presets; the join window if the measurement asks for it.
- **Files:** `engine/exports/`, `server/wire/exports.rs`, `web/components/export/`, `frontend/src/routes/p/[id]/export/`, `openapi.json` and generated types.
- **Changes:** the film request takes up to 20 mixes; each is its own job with its own cancel. When a file is done, read the engine's `export-reports` route and store the report in the job's result. Presets for YouTube, Shorts, Reels and TikTok set shape, size and loudness from one table that cites each platform's page. The engine's `headless-export` route does several mixes too, but holds one request open for all of them; the job queue gives progress and cancel, so keep ours and say why in the code.
- **Red first:** three mixes give three jobs; one failure leaves the others; a report with a fault shows as a warning.
- **Docs:** `user-guide/exports.md`. **Standards:** R, A, S.

#### `make-page` (L, Opus; merged last)

- **Goal:** a "Make a video" box on the projects page: words, source (album, search, files), length, shape, music.
- **Files:** `frontend/src/routes/+page.svelte`, `web/components/projects/MakeVideo.svelte`, `web/suite/make.ts`, `web/components/suite/SendToLibrary.svelte`, `frontend/e2e/make-video.spec.ts`.
- **Changes:** show the sentence's chips (route from `library-facts`), then a list of ranked picks the editor can prune; one approval creates the project, pulls, adds the song and starts `/prompt-reel`. Each step shows, can be cancelled, and can be resumed after a reload. No library: the box takes files, and says what the missing service would have added. With a write key, two buttons over `op-write`: "Draft it in the library" (a memory from the sentence) and "Send to the library" on project footage. Each says first what is sent and where.
- **Red first:** nothing is pulled before the approval; a failed pull keeps the project and says what is missing; the two write buttons are absent without a write key, and one press sends one request; the spec runs with a fake OpenProcessor.
- **Docs:** `user-guide/make-a-video.md` (new), `getting-started/first-project.md`. **Standards:** S, P, V.

#### `reel-check` (M, Opus; merged before `make-page`)

- **Goal:** a measured check of a finished cut, and the `/prompt-reel` skill that uses it.
- **Files:** `engine/reel_check.rs`, `server/wire/reel.rs`, `cutroom-mcp/src/reelTools.ts`, `skills/prompt-reel/`.
- **Changes:** from the proposed timeline and the engine's beats: each cut's distance from a beat, gaps, repeated or overlapping source spans, near-duplicates from the same stack, cuts inside a word (from the transcript), a laugh cut short and source sound much louder or noisier than its neighbours (from the sound facts), length against the target, shots too short to read. A check whose facts are missing is listed as not done, never as passed. The skill order is facts, sound facts, overview, shots, music, assemble, check, Double-check. The check reports; it changes nothing.
- **Red first:** hand-made timelines, one per fault, and one clean.
- **Docs:** the skill table in `user-guide/editing-with-the-assistant.md`; a paragraph for `make-a-video.md` goes to `make-page`. **Standards:** R, A, V.

#### `scopes` (M, Sonnet)

- **Goal:** waveform, RGB parade, vectorscope and histogram beside the player.
- **Files:** `server/scopes.rs`, `web/components/scopes/`.
- **Changes:** `GET /api/projects/{pid}/scopes?version=&t=&kind=` takes the engine's frame and runs FFmpeg's own `waveform`, `vectorscope` and `histogram` filters, off the async threads, at most two at once, five seconds at most. The page asks when paused or 300 ms after a drag, and drops late answers. The answer is a picture shown by its address, so the page needs no generated type.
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
| `music-fit` | M, Opus | `engine/music_fit.rs`, `server/wire/music_fit.rs`, `cutroom-mcp/src/musicFitTools.ts`, `skills/music-fit/` | Fit a song to a length by cutting whole bars from the engine's beats, keeping intro and ending, short crossfades at joins; proposed as a change. No time-stretching in the first version | joins fall on bars; the result is within half a bar of the target; too short a song says so | `user-guide/music.md` | R A V |
| `styles-page` | M, Sonnet | `frontend/src/routes/styles/`, `web/styles/`, `web/components/styles/` | Learn a style from reference videos (`learn*`, `styleGuides*` in the engine client), pick one per project, and list saved shots. Says that frames go to the chosen model | session states, failed video, delete with confirm | `user-guide/styles.md` (new) | S P |
| `direct-play` | L, Opus, high | first its own plan file in `docs/design/`, then `web/player/{controller.svelte,stream,direct}.ts`, `frontend/e2e/playback.spec.ts` | 06 §6: play a stretch that is one untouched clip from its preview copy, and swap to the rendered section when ready. The plan names what counts as untouched, the hand-over at a cut and the sound path. **Coordinator approves the plan before code** | any effect, mask, speed or mix setting turns it off; no jump over a frame at the hand-over | `architecture/overview.md` | S |

### Wave 6: engine clips, import, the desktop

| Lane | Size, model | Files | Changes | Red first | Docs | Std |
| --- | --- | --- | --- | --- | --- | --- |
| `adjustment-clips` | L, Opus, high; engine lane `ocr/adjustment-clips` | Scarlet `packages/timeline/src/{timelineSchema,ops}.ts`, `packages/render/src/{graph,segmentKey}.ts`, interchange notes; here `web/timeline/adjust.ts`, `web/components/timeline/AdjustClip.svelte` | A clip with effects and no picture, applied to what is below for its length. Exports to Final Cut and OTIO list it as left out. **Built 2026-12-28** (engine patch 0020) | two tracks under one grade render as one; the section cache notices a change; old timelines still parse | `user-guide/timeline-and-transcript.md` | E S |
| `fcpxml-import` | M, Opus | `web/media/fcpxml.ts` and tests, `web/components/media/FcpxmlImport.svelte`, `NOTICE` | Final Cut's XML back in, as a change to review, beside the OTIO import. Start from the logic of LTX-Desktop's `timeline-import.ts`, after checking its licence and crediting it; parse with the browser's `DOMParser` | round trip of our own export; a real Final Cut file; missing footage is named; a DTD or entity does nothing | `user-guide/exports.md` | S V |
| `desktop-slim` | M, Opus | `scripts/build_desktop.{sh,ps1}`, `apps/desktop/`, `engine/prepare.sh`, Scarlet `ocr/shared-node` if needed | 06 §4: run the engine's built JavaScript on the shared Node and make `whisper-cuda` an optional download with a checksum. Measure before and after | the package check finds one Node; filler detection still finds its runtime | `installation/desktop.md` | H R E |
| `shortcuts` | S, Sonnet | `web/keys.ts`, `web/timeline/{keyboard,shortcutGroups}.ts`, `web/components/timeline/ShortcutsSheet.svelte` | Change shortcuts, presets for Final Cut and Resolve keys, conflicts shown, reset. Kept in the browser | a conflict is refused; typing in a field fires nothing | a paragraph for `timeline-and-transcript.md`, reported to `adjustment-clips` | S |

### Wave 7: nested timelines, slow motion

| Lane | Size, model | Files | Changes | Red first | Docs | Std |
| --- | --- | --- | --- | --- | --- | --- |
| `compound-clips` | L, Opus, high; engine lane `ocr/compound-clips` | Scarlet schema, ops, `graph.ts`, interchange; here `web/timeline/compound.ts`, `web/components/timeline/CompoundClip.svelte` | A clip that holds a small timeline: make, open, take apart. **Built 2026-12-28** (engine patch 0021, `16_compound_clips_plan.md`), three levels deep | take apart gives back the original; sound and picture stay in sync; exports flatten it | `user-guide/timeline-and-transcript.md` | E S |
| `smooth-motion` (contract owner) | M, Sonnet | `suite/smooth.rs`, `server/wire/smooth.rs`, `web/components/inspector/SpeedGroup.svelte`, `openapi.json` | Smooth slow motion as a job: FFmpeg `minterpolate` makes an in-between copy of the used part only, then proposes the swap. Needs no Scarlet patch. RIFE is left out: its last push was January 2024 | 30 fps at quarter speed gives true in-between frames; 60 s at most per job; cancel cleans up | a paragraph reported to `compound-clips` | R A S V |

### Wave 8: AI masks

Click a person or a thing, get a mask that follows it, and use it: cut it out, blur or grade only it (or everything else), keep it in frame. OpenProcessor does the segmentation (D6). Its video route does not exist yet (§4), so the three lanes are built against the contract below, tested with a fixture, and tried live on a prototype.

#### The contract

The coordinator commits it as `docs/design/08_mask_contract.md` with JSON examples in the seam commit, and sends it to OpenProcessor. Theirs decides: when they answer with another shape, only our adapter changes.

- **Start:** `POST /curation/projects/{project}/library/videos/{image_id}/masks` with `start_ms`, `end_ms` and up to 4 objects. Each object has prompts at a time: clicks (`x`, `y` from 0 to 1, keep or leave out), a box, or a word. Answers with a job id. Repeating it with the same request id gives the same job.
- **Follow, cancel:** the job routes OpenProcessor already has.
- **Result, per object:** a score; a **track**, one box per frame with its time and whether the object is visible; a **matte**, one grey video, lossless, white where the object is, with the size and the frame times of the source range. An outline is not enough: it has no holes, no parts and no soft edge.
- **Correct:** the same call with more clicks at any time in the range.
- **Limits:** 60 seconds and 4 objects a job; busy answers 429 with `Retry-After`; an item the library does not show answers 404.
- **Not in the library:** the editor presses "Send to the library" first (`op-write`). The prototype takes a file from the shared folder instead.

#### `matte-engine` (L, Opus, high; engine lane `ocr/matte`)

- **Goal:** Scarlet can use a moving mask. Today a clip mask is a line, circle or rectangle on the canvas, and a grade mask is a keyframed box or ellipse; neither takes a picture as a mask. A baked see-through video is no way round it: previews of see-through **video** files lose the transparency (only graphics keep it).
- **Files in Scarlet:** `packages/timeline/src/{timelineSchema,ops}.ts`, `packages/render/src/{graph,effects,graphOptimize,segmentKey}.ts`, media kinds and clean-up in `apps/server`, interchange notes. After `adjustment-clips` and `compound-clips`, which change the same files.
- **Changes:** an optional `matte` on a video clip: the matte's media id, its start in source seconds, `use` (`cutout`, or `effects` to limit the clip's picture effects to it), `invert`, `feather` and `grow`. It is tied to the **source**, so trims, speed, freeze and reverse keep it in place, and it is applied before the clip's own framing. FFmpeg's `alphamerge` does the cut-out and `maskedmerge` the effects, both already used in this renderer. The matte file is project media with a role that keeps it out of the bin and safe from clean-up. The section cache key holds its stamp. A clip that plays past its matte shows a warning, not a wrong picture. Final Cut and OTIO exports list it as left out.
- **Red first:** a moving white square as the matte shows exactly those pixels at five times, also when trimmed, at double speed, reversed and on a preview copy; `effects` with blur leaves the inside untouched; a new matte file changes the section key; timelines without one render byte for byte as before; a variable frame rate source stays within one frame.
- **Docs:** none of its own. **Standards:** E.

#### `mask-service` (M, Opus; the prototype)

- **Goal:** a stand-in that speaks the contract, so everything can be tried before OpenProcessor releases its route. **It is a prototype and says so everywhere.**
- **Files:** `prototypes/mask-service/` (its own Cargo workspace and lock file, `README.md`, `Dockerfile`, `docker-compose.yml`), `scripts/test/fixtures/masks/`.
- **Two parts:**
  - *Fixture, no card and no model:* `--fake` answers every job with a moving ellipse, its track and matte, made with FFmpeg. The end-to-end suite and the page's tests use this. It also has a "slow", a "fails half way" and a "busy" mode.
  - *Real:* the Rust library `sam3rs` 0.4.0 from crates.io (Apache-2.0, the version OpenProcessor pins), which takes clicks on one frame and follows the object forwards. Backwards is a second run over the frames in reverse. A word goes through its text prompt first, then a click inside the best mask. FFmpeg reads the frames and writes the matte. One job at a time, queue of 4.
- **Why here:** it is small, it is Rust (this repo has no Python), and it is versioned with the contract. It is **not** a member of our workspace, not in the app image, not in setup, not in `STANDALONE_FILES`, never published, and off unless `CUTROOM_MASKS_PROTOTYPE_URL` is set.
- **Weights:** never committed, copied into an image, or downloaded by our scripts. The README says how the owner gets the three files after accepting Meta's SAM licence, with OpenProcessor's pinned revision and hashes, and mounts the folder read-only. The licence bars some uses; the README links to it.
- **Removed** in the change that turns on OpenProcessor's own route. Its code is offered to them as a reference before that.
- **Red first:** the contract's JSON examples round-trip; the fake's matte has the frame count and times of its source, with a variable rate too; busy is 429 with `Retry-After`; cancel stops within a second and leaves no file; a path outside the shared folder is refused. The real path runs only in gate M.
- **Docs:** its README, and one line in `developer-guide/testing.md`. **Standards:** R, A, H, P.

#### `ai-masks` (L, Opus, high; contract owner)

- **Goal:** the feature: ask for a mask, see it, correct it, use it.
- **Files:** `suite/masks/` (`mod.rs`, `openprocessor.rs`, `prototype.rs`), `server/wire/masks.rs`, `web/masks/`, `web/components/masks/`, `web/components/inspector/MaskGroup.svelte`, `cutroom-mcp/src/maskTools.ts`, `skills/follow-subject/`, `openapi.json` and generated types.
- **Changes, server:** one provider trait with two adapters. OpenProcessor's is used when it lists the ability; else the prototype when its address is set; else the feature is off with the reason. A job checks the range, sends the prompts, follows progress, checks that size, length and frame count of the matte fit the source, imports it through the engine and **proposes** the change. Masks are kept by source, range and prompts, so asking again costs nothing.
- **Changes, page:** "Mask" on a selected clip: click or shift-click on the paused picture to keep or leave out, draw a box, or type a word; choose the range (the clip as used, by default). The mask shows as a tint over the player and as black and white. Then: *Cut out*, *Blur or grade this*, *Blur or grade the rest*, *Follow in frame*; edge softness and size. "Fix from here" adds clicks at the playhead. Every action works from the keyboard, and each state (asking, waiting, failed, off, prototype) has its sentence. Results of the prototype carry the label **Prototype** in Settings, on the job and in the clip's inspector.
- **Follow in frame:** the track becomes a few smoothed position keys on the clip, inside the picture's edges, never one per frame. Needs no matte, so it works before `matte-engine` merges.
- **Assistant:** `mask_subject` starts the job for a word and a clip and proposes the result; it never sends the picture anywhere but to the chosen provider.
- **Red first:** wiremock for both adapters: job, progress, cancel, busy, a matte of the wrong length refused, a hidden item's 404 shown as "not available"; the same request twice makes one job; no `autoApprove`; the track of an object that leaves the picture holds instead of jumping; vitest for clicks mapped through crop, rotation and a phone-shaped canvas. Playwright on the fixture: click, mask, cut out, undo, export, and the exported frame has the hole where the ellipse was.
- **Docs:** `user-guide/masks.md` (new), with what a mask is not good at (hair, motion blur, glass); a section in `integrations/suite.md`. **Standards:** R, A, S, P, V.

### Any gap between waves: `pin-2` (M, Opus)

Runs **alone**, when at least #1908 and #1909 have merged upstream. Repeat the `pin` lane's steps: merge the tag into the fixes branch, Scarlet's tests, `export_patches.sh`, `prepare.sh`, contract tests, the wave 0 checks by hand. Watch #1894, which touches `effects.ts`, `graph.ts` and `segmentKey.ts` as patches 0008 and 0013 do. Drop any patch upstream now covers. Do it before `adjustment-clips` if possible: that lane changes the same files.

### Owner-attended: desktop packages (D9)

06 §5: `scripts/build_desktop.sh` on a Mac and `build_desktop.ps1` on a Windows machine, following `docs/release/desktop_checklist.md`. A person installs and drives each. No heavy model work runs on either machine. Best after `desktop-slim`; possible after wave 4.

## 7. Ledger

"Free" means it arrives with the engine and needs only the wave 0 check. "Excluded" always has its reason; §8 gathers them.

### 7.1 Setup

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

### 7.2 Rust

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

### 7.3 Web, MCP, skills and end-to-end tests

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

### 7.4 AI media

| ID | Change or finding | Lane |
| --- | --- | --- |
| AI1 | media overview tool (A3) | `overview` |
| AI2 | keep library facts (A1) | `library-facts`; the summary line in `engine-media` |
| AI3 | highlights, spans, people, stacks (A2) | `library-facts` |
| AI4 | configure local models (B1) | `local-models`; per-provider value in `engine-media` |
| AI5 | fix the skills (A6, C1, C2) | `skills-results`, then `overview` for the new tools |
| AI6 | thumbnails in `find_moments` (A4) | `overview` |
| AI7 | keep speaker names (A5) | `audio-engine` (one job for the whole recording), `engine-media` (Scarlet takes the turns) |
| AI8 | return whole items (B2) | `skills-results` |
| AI9 | a way to hear | `sound-facts`: text facts from the OpenTranscribe engine (D5) |
| AI10 | portrait-aware sheets (C3) | `engine-media` |
| AI11 | helpers get our read-only tools | `engine-media` |
| AI12 | neighbouring shots for generation | `gen-frames` |
| AI13 | Haiku 5.5 compacts at 100,000 tokens (C4) | `local-models`; per-provider value in `engine-media` |
| B3 | inputs apply to every model of a server | `local-models` |
| AIm | measure before and after | gates E1 and E2 (D4) |
| SV1 | setup finds no service, stores no key, tests nothing; the default network `open-suite` is one nobody creates | `suite-setup` |
| SV2 | status counts any HTTP answer as reachable, a 401 or 404 included | `suite-setup` |
| SV3 | clean-up messages written by hand, marked unverified (they match the branch today) | `audio-engine` |
| SV4 | named clients of the engine cannot use the transcription route | `audio-engine` |
| SV5 | nothing has run live against an engine | gate S |

### 7.5 Next steps after 0.1.1 (`06_next_steps.md`)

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
| N9b | OpenProcessor write access | decided yes (D2); `op-write` in wave 3, its buttons in `make-page` |
| N9c | confirmed people | video: `library-facts`, from the face tracks' state. Names in OpenProcessor's people lists carry no state, so they are not sent to the model |

### 7.6 Upstream: merged since our pin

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

### 7.7 Upstream: open or closed items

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
| video scopes | none on the page | `scopes` |

### 7.8 Features against Final Cut and Resolve

| Feature | Lane or reason |
| --- | --- |
| Highlight reel from a prompt | `make-page`, `reel-check`, with `library-facts`, `overview`, `reel-music` |
| Ranked good moments; object and action search | `library-facts` |
| Search in project media that is not in the library | `library-facts` measures it; full search through `op-write` |
| Beat detection for the editor | `timeline-beats` |
| Music chosen; music fitted to a length | `reel-music`; `music-fit` |
| Rough cut from a script | `quick-actions` |
| Silence, filler and retake removal | already there |
| Clips from a long video; chapters | `quick-actions` |
| Shot-change detection | `timeline-beats`, on the engine's route |
| Auto reframe | faces and speakers already there; any subject by "Follow in frame" in `ai-masks` |
| Multicam by speaker; viewer | `quick-actions`; `multicam` |
| B-roll, voice-over, generated picture and video | already there |
| Laughter and tone cues without linking by hand | `sound-facts` |
| Applause and other named sounds | `sound-facts` by phrase; as ready-made events once OpenTranscribe names them |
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
| Wheels, curves, qualifier, windows; copy a grade, stills | `color-panel` |
| Scopes | `scopes` |
| Shot match | already there |
| AI masks of people and objects: cut out, blur or grade inside or outside | `matte-engine`, `ai-masks`; on the prototype `mask-service` until OpenProcessor has the route (D6) |
| Object removal, relight, depth, face tools | excluded: no suite service, low value |
| Node graph, OpenFX, tracking panels | excluded: plan §6 "Never" |
| Smooth slow motion | `smooth-motion` |
| Noise clean-up, isolate a sound | written; `audio-engine` moves it to the shared client; live in gate S on an engine from `next/audio-engine` |
| Meters; automatic mix | `meters`; `quick-actions` |
| HDR mastering | excluded: large, low value |
| Batch export of all mixes | `batch-export` |
| FCPXML import | `fcpxml-import` |
| Collaboration | excluded: one-owner app, large |
| Memory import loses its music | `reel-music` |
| Two outdated texts (`family-film`, `find_moments`) | `skills-results` |
| Text-only local models cannot pick shots | `library-facts` (facts and scores as text), `local-models` |
| Projects and reels from Open WebUI | `ow-tools` |
| Both services set up without editing files; a true status | `suite-setup` |
| Reels never judged (G1, G2) | gates E1 and E2 |

## 8. Excluded, in one place

- **Waiting for upstream:** #1548, #1645, #1772 and #1771. Re-check at each pin move. (#1894, #1908, #1909, #1910 and #1911 are not excluded: they are `pin-2`.)
- **Waiting for another project or for hardware:** named sound events beyond laughter (OpenTranscribe), a state in the short people lists (OpenProcessor), the macOS renderer, a run on macOS, WSL or arm64. Masks without the prototype label wait for OpenProcessor's video route.
- **Plan §6 "Never":** YouTube and Drive uploads, Google Photos, linked computers, node compositing, plugins.
- **Not ours:** #1883, #1906, #1382, Scarlet's updater and Settings screens.
- **We already have another way:** Immich (OpenProcessor), Codex images (Hearth).
- **Withdrawn in version 3:** `hearing` (a local model that listens) and `cues-send` (a second upload to OpenTranscribe). `sound-facts` does both jobs.
- **Not built, because something has it:** beats, silence, retakes and mix loudness (Scarlet); near copies, highlights and music analysis (OpenProcessor).
- **Large for little value here:** HDR mastering, collaboration, object removal, relight and face tools.
- **Waiting for a yes:** upstream pull requests of our own fixes.

## 9. Sources, and what is not verified

Read on 2026-12-26 for this plan:

- Claude vision, sizes and limits: <https://platform.claude.com/docs/en/build-with-claude/vision>
- Claude Code windows and compaction: <https://code.claude.com/docs/en/model-config>
- Claude Code settings order and managed settings: <https://code.claude.com/docs/en/settings>, <https://code.claude.com/docs/en/managed-settings>
- MCP result limits and pictures: <https://code.claude.com/docs/en/mcp>
- reqwest 0.13.5, system proxies on by default: <https://docs.rs/reqwest/0.13.5/reqwest/>
- Web Audio `AnalyserNode`, which leaves the sound unchanged: <https://developer.mozilla.org/en-US/docs/Web/API/AnalyserNode>
- SAM licence: <https://github.com/facebookresearch/sam3/blob/main/LICENSE>
- FFmpeg `waveform`, `vectorscope`, `histogram`, `minterpolate`: options from `ffmpeg -h filter=<name>` on the development host. The manual is <https://ffmpeg.org/ffmpeg-filters.html>; each lane reads its filter's section, and those of `tile`, `blurdetect` and `ebur128`, before starting.
- Scarlet `v0.1.1666` source and open pull requests; Hearth's gateway route.
- OpenTranscribe: tags and releases; `release/v0.7.0` (`engine/`); `next/audio-engine` at `5f3b43b2dd` (`engine.proto`, the sound models, `docs-site/docs/operations/engine-shared.md`). OpenAudio `next/engine`: how it runs an engine of its own.
- OpenProcessor: `contracts/openapi/curation.json` on `main` (v0.7.0) and `int/v080`, the scope rules in `src/routers/_access.py`, `docker/segmenter/README.md`, plans 34, 35 and 37 on `int/engine-speed`, and the local checkout of `sam3rs` (0.4.0: README, `src/cuda/video.rs`).
- Our own calls to both: `crates/cutroom-suite`, `crates/cutroom-engine/src/transcribe.rs`, the Compose files, the setup script. `docker ps` and network listings for what runs.

Not verified:

- No lane's design was tried. "The engine has it" means its route or operation is in the source.
- Neither end-to-end cause is proven. The code allows both explanations of TE2, and the trace was not opened. For TE1 the kernel log fits in time, but other tests passed while interfaces changed too.
- The FFmpeg in our image and in the desktop packages was not checked for these filters.
- Neither service was called with a key. What a route returns is from its contract, not from an answer. The running OpenProcessor's music library was not checked.
- No mask was made. `sam3rs` publishes 29 frames a second for one object at 720p on an RTX 5090; the A6000 was not measured, and SAM 3's weights need the owner's acceptance first. That the matte design renders at a useful speed is a judgement from the code.
- The engine was not run, on a card or without. Whether its v0.7.0 images are on a registry was not checked there; the copies on this host show no registry digest.
- Laughter is experimental by OpenTranscribe's own account: neither model alone reached the precision it asks for.
- Whether Scarlet's own speaker analysis runs in our image is unknown. It downloads two models from Hugging Face on first use.
- The size of the engine's models and the memory it needs were not measured; `suite-setup` reads them from the engine.
- Lanes in waves 5 to 8 name files as they are today. Check each card's file list against the tree when its wave starts.
- Sizes are judgement, not measurement.

## Added 2026-12-26: local sound generation (wave after wave 3)

The owner asked for local music and sound effects in Hearth, as a new app in the Open series (working name
OpenSoundRoom). The plan is `docs/plans/sound_generation_plan.md` in the `open-suite` repo; its §10 holds OpenCutRoom's
four lanes (generation kind, page, assistant tools, library search with Openverse and Freesound). They form their own
wave after wave 3, and `gen-frames` moves behind `gen-sound`. Epidemic Sound waits for a written answer from them.

The same wave adds **online music libraries with the user's own account**, beside local generation: an Epidemic Sound
connector (their MCP server, the user's own key, off by default, labelled: Epidemic's docs say it is not built for web
apps or backends, so it can be refused or need their permission) and an Artlist connector that stays off until the user
has Artlist API access (enterprise only). Openverse and Freesound need no subscription.
