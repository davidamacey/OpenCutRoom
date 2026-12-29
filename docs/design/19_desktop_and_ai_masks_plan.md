# Desktop apps with the audio engine inside, and AI masks

**Status (2026-12-29):** plan. Nothing in it is built except what the "today" tables say.

The two large features left. Either part can be done alone. Read the root `CLAUDE.md` first; the lane rules are
`07_upstream_and_ai_media_plan.md` §5. For the desktop this replaces the card `desktop-slim` of plan 07 and §4 and §5
of [06](06_next_steps.md). For masks it replaces the build order of [12](12_ai_masks_plan.md) §6 from phase B on; the
shapes stay in [13](13_mask_contract.md).

Marks: **[code]** read in code or measured on a file on 2026-12-29. **[notes]** from the other project's own notes, not
repeated by us. **[docs]** the vendor's page, listed in §C. **[untried]** nobody has done it. Everything unmarked is a
decision or a step of this plan.

## Owner decisions that bind it

- Keep today's wiring (built-in whisper.cpp, or an engine at an address) until the app works well with what it has.
  Only then put the Rust engine into the bundles. Docker keeps the engine in its own container.
- whisper.cpp stays as the fallback on every system. The engine never replaces it.
- Packages are not built for every release. macOS and Windows wait until the Linux features are stable. Signing waits.
- No model weights in an image or a package. Each model's licence is shown where it is installed or used.
- Masks are free and open source, use SAM 3 for everything, are served by OpenProcessor, and come after the current
  release, together with video analysis.

---

## Part A: desktop apps

### A1. Today

| Fact | Mark |
| --- | --- |
| Linux deb and AppImage, a Windows NSIS installer and a macOS app and dmg have build scripts: `scripts/build_desktop.sh`, `scripts/build_desktop.ps1` | [code] |
| Newest published packages: Linux 0.2.1 (deb 316 MB, AppImage 917 MB). None for macOS or Windows | [code] |
| No package was ever installed and driven through `docs/release/desktop_checklist.md`. No macOS or Windows build is on record | [untried] |
| The server runs inside the app on loopback; engine, Node, `cutroom`, `scarlet-net`, whisper.cpp and the browser are child programs | [code] |
| The published Linux packages need glibc 2.39 (Ubuntu 24.04, Debian 13) | [code] |
| The microphone permission code is there for all three systems; tried only with WebKitGTK's mock microphone ([18](18_dictation_plan.md) §6) | [code] |

Staged files of the last Linux build, 751 MB before packing [code]:

| Piece | MB | Can it go? |
| --- | --- | --- |
| headless browser | 283 | needed for captions and graphics; question 2 |
| `scarlet-engine` (Node with the engine's code in it) | 148 | yes: 127 MB of it is a second Node |
| `cutroom-node` | 127 | no, it runs everything |
| `whisper-cuda` | 51 | yes, if the Vulkan build does as well |
| `cutroom` | 43 | no |
| speaker and filler runtimes | 62 | no |
| `scarlet-net` | 23 | no, the engine writes the assistant's files through it |

### A2. The Rust audio engine on each system

Read in OpenTranscribe `release/v0.7.0`. **The engine is built for Linux only.**

| | Linux x86_64 | Windows | macOS |
| --- | --- | --- | --- |
| Built by its project | yes, CUDA and CPU images; CPU also for arm64 [code] | no [code] | no [code] |
| Would it compile? | yes | not as it stands (below) | not as it stands (below) |
| Graphics card | NVIDIA only | the same CUDA code, [untried] | none. `speakrs` and `scriptrs`, which it uses for speakers and Parakeet, have a Core ML feature; the engine does not use it. A Swift probe is in `apple/Probe`; its commit says it had not been compiled against Apple's SDK |
| Its project's own plan | shipping | WSL 2 now; native installers "a later roadmap item" | a native program is a goal of its 1.0.0 |

**Why it does not compile elsewhere** [code], from reading, not from trying:

- `ot-engine-audio` depends on `landlock` and `seccompiler` on every target and builds `sandbox` and `child`
  unconditionally. `child.rs` uses `pidfd_open`, which only Linux has. This sandbox holds the media decoder.
- `ot-whisper/src/stamp.rs` and the sound spool use `std::os::unix`, which Windows does not have.
- Its `deny.toml` and `about.toml` name two targets, both Linux.

**What a Linux bundle would carry** [code], measured on the project's local `engine-lite` image (CPU, amd64):

- the program `ot-engine`: 317 MB, 52 MB packed with `xz -3`. It needs glibc 2.39, as our packages do, and links only
  libc, libm and libgcc;
- its own FFmpeg 9.1: 24 MB, **GPL-3.0-or-later**, plus the system libraries that needs (not listed yet);
- for a graphics card instead: a 381 MB program and 609 MB of cuBLAS.

The CPU profile says of itself that its values are provisional and not measured on a CPU host. OpenTranscribe's guide
says CPU transcription runs "near real time at best". Whether it beats whisper.cpp on a laptop is unknown, and that is
the question the engine must answer before it goes in (A-4).

### A3. Phases

Order: A-1, A-2, then A-3 and A-4 in either order, then A-5 and A-6. A-7 when the owner decides.

#### A-1. A current Linux package, driven by a person

**Starts:** now, when the owner wants one. No new code expected.

1. `scripts/build_desktop.sh` from a clean commit, or `ROUND_DESKTOP=1` in the round.
2. A person ticks the Linux lines of `docs/release/desktop_checklist.md` on Ubuntu 24.04 with the deb and on a second
   distribution with the AppImage, and dictates with a real microphone.
3. Each fault gets a failing test in the desktop crate or a `frontend/e2e` spec, then the fix.

**Done when:** every Linux line is ticked. This is also the gate "Linux is stable" for A-3; the owner says so.

#### A-2. `desktop-slim` (M, Opus)

**Files:** `scripts/build_desktop.{sh,ps1}`, `engine/prepare.sh`, `apps/desktop/src-tauri/src/{layout,settings,platform}.rs`,
the three `tauri.*.conf.json`, `apps/desktop/README.md`, `docs-site/docs/installation/desktop.md`.

1. **One Node.** Run the engine's built JavaScript with `cutroom-node`, as the Docker image already does:
   `EngineProgram::Source` in `cutroom-core` is that path, and the Dockerfile stage `engine-runtime` is the list of
   files. So the app stops setting `CUTROOM_ENGINE_BIN`, stages those files, and drops `scarlet-engine` from the
   programs. `prepare.sh --prune` gives production packages only. No engine patch is expected.
2. **Check every `isSea()` branch**, since each now takes its other side (`rg 'isSea\('` in `apps/server`,
   `packages/render`, `packages/mcp`): filler and speaker runtimes come from `node_modules`; `scarlet-net` and
   `whisper-cli` are found beside Node or through `SCARLET_BIN_DIR`; the Mac frame renderer, PDF and window capture
   need a look. The two copied runtimes then go, or they would ship twice.
3. **If `node_modules` is larger than what it replaces** (148 MB and the runtimes), bundle the engine to one file with
   esbuild, as Scarlet's `build-sea.mjs` does in its first step, and run that with `cutroom-node`.
4. **Vulkan instead of CUDA for whisper.cpp.** One build serves NVIDIA, AMD and Intel and needs no download code.
   Compare both on one NVIDIA card with the same file. Only if Vulkan is much slower does CUDA become an optional
   download with a pinned checksum.
5. **The AppImage is nearly three times the deb.** Unpack it and list what `bundleMediaFramework` and linuxdeploy
   added before changing anything. Tauri documents that this option adds GStreamer and grows the file [docs].

**Why it comes before macOS:** Node's page says single-file programs on Intel Macs are "not currently supported"
[docs]. Without the single file that limit is gone, the AppImage repacking for `scarlet-engine` goes, and on a Mac
fewer programs of ours are unusual to sign. More `.node` and `.dylib` files then need signing: `sign_resources` must
cover the staged `node_modules`.

| Check | Tier |
| --- | --- |
| red first: the layout has one Node, and an engine entry that is missing is reported | desktop crate tests (hook) |
| the built package holds exactly one Node; its programs equal the staged ones | the script's own check, `release` tier with `ROUND_DESKTOP=1` |
| from the package: transcription, speakers, filler words, captions, a PDF, an export | by hand, once, on Linux |
| sizes before and after, in this file | the lane |

#### A-3. macOS and Windows packages, with whisper.cpp inside

**Starts:** the owner calls Linux stable. **No Rust engine inside.** A user who runs one on a home server names its
address in Settings, as on Linux.

1. Build on the machine itself, from a terminal at it. Tauri documents building Windows installers from Linux only as
   a last resort [docs].
2. macOS first on Apple silicon; Intel only if somebody asks (question 3).
3. Tick the system's lines of the checklist, plus dictation with a real microphone, and on the Mac the Final Cut round
   trip.
4. Expect faults in paths, file locks and quitting. Each gets a test that fails on that system.
5. Publish as "unsigned, for testing" only if the owner wants that before A-7.

**Done when:** a person has driven each package on a machine that never ran the app. **Tier:** the desktop crate's
tests run on that system; the rest is the checklist. No model work runs on these machines.

#### A-4. The Rust engine inside the Linux package (L, Opus)

**Starts:** A-2 is done, the owner says go, and OpenTranscribe has released the engine
([10](10_audio_engine_plan.md) §3.6).

**Step 0, a measured go or no-go (half a day).** In the released CPU image, with the CPU limited to 8 threads: a
10-minute talk and a 30-second dictation, against our whisper.cpp with the same model size. Record time, peak memory
and errors by eye, and which abilities the CPU engine lists as ready (loudness, clean-up, laughter, speakers,
separation). **Go** when it is at least as fast, or gives features whisper.cpp lacks at a speed people will accept. The
owner sees the table first.

1. **Take, do not build.** The build script copies `ot-engine`, its FFmpeg and its licence files out of the released
   image, pinned by digest, as it already takes Node from the builder image. Nicer: OpenTranscribe attaches the program
   to its release with a checksum (ask 1).
2. **Where:** Linux keeps programs under `bundle.resources` in `bin/`, because linuxdeploy rewrites what it finds;
   add `ot-engine` to the AppImage's restore and compare lists. On the other systems it would be an `externalBin`,
   whose file needs the target triple in its name [docs].
3. **Run it** with the supervisor we have (`crates/cutroom-engine/src/{supervisor,process}.rs`), not
   `tauri-plugin-shell`: the page has no Tauri API, and one supervisor already handles restart, logs and stop. Split
   out what is particular to Scarlet; do not copy it.
   - loopback only: `server.http_bind` and `server.grpc_bind` default to every interface and must be set;
   - free ports chosen at start; a new secret in a private file in the data folder;
   - scratch, spool and models under the data folder, `ffmpeg_path` at the bundled one, the `desktop` CPU budget;
   - start only when a model is installed and no other engine is named in Settings; its stop fits in the app's 60 s.
4. **The rest is reuse:** `EngineConfig` gets this address, secret and folder; `transcription.rs` switches when the
   engine answers and goes back to whisper.cpp when it does not. Settings says which one is in use.
5. **Models:** a card in Settings runs the engine's own `models` command, as `scripts/engine-models.sh` does, and shows
   size and licence before each download.
6. **Licences:** the engine is AGPL-3.0-or-later like us. Its FFmpeg brings the GPL source offer to the Linux package
   too, which so far ships no FFmpeg: extend `scripts/licenses/ffmpeg.txt`, `NOTICE` and `third_party.sh desktop`. Try
   the distribution's FFmpeg through `ffmpeg_path` first; if the engine's checks pass with it, none is shipped.

| Check | Tier |
| --- | --- |
| red first: ports on loopback, a private secret, no start without a model, stop kills it, a crash falls back to whisper.cpp | `unit`, with a fake program (`cutroom_core::fixtures::write_program`) |
| the package's `ot-engine` equals the released one; no model weights inside | build script, `release` tier with `ROUND_DESKTOP=1` |
| `live-engine` and `live-transcript` specs against the installed app's engine | `e2e` with `E2E_ENGINE=1`, by hand |
| quit, crash and kill leave no process | checklist, a person |

**Graphics card, afterwards:** never in the package (381 MB and 609 MB). A download with a checksum, offered when an
NVIDIA card is seen. NVIDIA's licence lists cuBLAS among the files that may be passed on with an application, under
conditions [docs]; read it in full in that lane.

#### A-5. Live words while dictating

The design is [18](18_dictation_plan.md) §4: a relay in `cutroom`, an `AudioWorklet` in the page, `/speech` when the
socket is refused. It serves Docker and desktop alike. What stops it today:

| Obstacle | Whose |
| --- | --- |
| `/v1/live` takes only a token of OpenTranscribe's API, checked in Redis, for a session that is recorded | theirs: ask 2 |
| The CPU profile has no live slot, and the CPU build has no streaming model [code] | theirs: ask 3 |
| So at first live words need an NVIDIA card: a Docker install or a named home engine, then Linux with the card download. **None on a Mac or a laptop without a card** | question 4 |

**Build now:** nothing. A relay with no session to open would be dead code. **When ask 2 is met:** the four steps of
plan 18 §4, tested against `ot-live-fake-engine` (`unit` and `e2e`), then one live run on a card.

#### A-6. The engine on macOS and Windows

**Not our code.** We ask; OpenTranscribe decides. Before anybody plans packages around it:

1. **They make it compile** for `aarch64-apple-darwin` and `x86_64-pc-windows-msvc` with the `cpu` feature: the Linux
   sandbox behind `cfg(target_os = "linux")`, and a stated answer for the decoder on the others. Dropping the sandbox
   there is a security decision of its owner, not a build fix.
2. **They run their tests** on both systems. It has never been tried.
3. **Then step 0 of A-4** on a real Mac and a real Windows laptop, one short job at a time.
4. **Go** only if it beats the whisper.cpp we ship, which already has a GPU build on Windows (Vulkan). On a Mac a CPU
   engine is unlikely to win; a Core ML or Metal backend is a project of its own.

Our part after a go is small: the program as `externalBin`, its entitlement check, one more line in the checklist.

#### A-7. Signing

The scripts already do the work: Developer ID, notarising and stapling on macOS, `bundle.windows.signCommand` on
Windows. What is missing is the owner's.

| System | Needs | Then |
| --- | --- | --- |
| macOS | a paid Apple developer account (99 USD a year) and a "Developer ID Application" certificate, which only the account holder can make. Apple requires every program inside to be signed, with the hardened runtime and a timestamp [docs] | set the four `APPLE_*` variables and build at the Mac; test a browser download on a Mac that never ran the app |
| Windows | a certificate, or Azure Artifact Signing (a paid subscription and an identity check). Certificates of both kinds build SmartScreen reputation over time, so the first signed release may still warn [docs] | set `CUTROOM_WINDOWS_SIGN_COMMAND`; the installer and the program must both say `Valid` |
| Linux | nothing | checksums, as now |

Agents never see a password or a certificate. The owner sets the variables in their own terminal.

### A4. Licence duties of a package

Before a package is published: `LICENSE`, `NOTICE` and every third-party text inside (`third_party.sh`, which stops on
a licence outside `deny.toml`); the FFmpeg source kept for as long as the offer says, with a GPL build inside; the
image and package check for model weights; a vulnerability scan of `scarlet-net`, which the image scan does not cover;
"not signed" in the notes when that is so.

### A5. Asks to OpenTranscribe

1. The engine program for Linux as a release file with a checksum, or a promise that the image layout stays.
2. A named client may open `/v1/live` with its own key, for a session that is not recorded and needs no Redis.
3. A figure for live words on a CPU, or the statement that there will be none.
4. Whether they want macOS and Windows builds with the `cpu` feature, and who does it.

---

## Part B: AI masks

### B1. What exists

**Here** [code], since 0.4.0, and off without a service: the clip's `subjectMask` and its drawing (engine patches 0017
and 0019), the page (click, box, words, tint, follow, correct), the routes, the job, the kept mask videos, the trait
`MaskProvider`, an HTTP adapter for contract 13, and a stand-in in the browser tests. Nothing has run on a real model.

**OpenProcessor** [code], on `int/engine-speed` and `int/svc`. Neither branch is pushed or released.

| Piece | State on 2026-12-29 |
| --- | --- |
| `SegmentPrompt`: clicks or words on one picture, a full-size mask in run lengths | **served by the real engine with SAM 3**, no longer only by the fake. Their test on ten public photos: median overlap 0.90 for one click and 0.91 for a word; first click 133 to 179 ms, later ones 43 to 67 ms [notes] |
| Install | `--tiers engine,segmenter`; SAM 3 loads when asked for and leaves the card when idle; 2.5 GB loaded, 3.1 GB at most [notes] |
| A box as a prompt | refused with SAM 3 (`max_prompt_boxes` is 0). It waits on a change to their library that is not approved, or on SAM 2.1 |
| `AnalyzeVideo` with `tracks` | follows **detected** objects as numbered boxes. No masks, and not an object you point at |
| `TrackMasks`: a mask through a range of a video | **does not exist**: not in the contract, the fake or the engine. Drafted in their plan 39 §B4; its five cards start after their proof on single pictures |
| Fake engine `op-vision-fake` | answers `SegmentPrompt` and `AnalyzeVideo`; no card needed |

Their run lengths, coordinates, time rule, four objects and hidden-object rule are the same as ours, on purpose.

### B2. What is missing for video

| Missing | Who |
| --- | --- |
| The method: start with prompts at a time, one mask a frame, forward, back or both, a stated end | OpenProcessor, `msk-contract-track` |
| Every frame of a range as the model takes it, also backwards | OpenProcessor, `msk-frames` |
| The tracker run on the card, with a person's click let in between two frames | OpenProcessor, `msk-track`, `msk-track-front` |
| A proof on known videos, and its speed on our cards. **Nobody knows that speed yet** | OpenProcessor, `msk-proof-video` |
| Prompts at more than one time in a call: 1 at first | our adapter works round it (B-4) |
| Sending the clip: files on a mount they can read, or at most 200 MB of bytes | our adapter cuts the range (B-2) |

**Edges.** SAM 3 draws on 288 x 288 cells over the picture: 6.7 x 3.8 pixels a cell at 1080p. Good enough to blur a
background or grade a person; hair and fingers will look soft or cut. The page and docs must say so. Better edges are
phase B-6.

### B3. The adapter

A second `MaskProvider` in `crates/cutroom-suite/src/masks/`, `vision.rs`, speaking `op.vision.v1beta1` over gRPC. The
page, routes, job and drawing do not change.

- **Contract:** copy `vision.proto` unchanged into `crates/cutroom-suite/proto/` with a pin and checksums, as
  `engine.pin` does for the audio engine, and generate it in the same `build.rs` (`protox`, `tonic-prost-build`, both
  in the tree). It is a beta: the package name changes once, to `v1`, and with it every call.
- **Sign-in:** three settings beside `masks_url`, shaped like the audio engine's: address, client name, secret file.
  Each call sends the secret, the name, queue class `interactive` for a click and `bulk` for a follow, and a deadline.
  Their operator makes the client (`./openprocessor engine-clients add opencutroom --class interactive`).
- **Network:** a compose overlay that joins their engine's network, as `docker-compose.engine-shared.yml` does for
  audio. Another machine needs their published port and its certificate.
- **Abilities** come from their `Capabilities`: prompts without a box while `max_prompt_boxes` is 0, the model's name,
  one quality while there is one model, follow only when `TrackMasks` is served.

| Ours | Theirs | The adapter |
| --- | --- | --- |
| up to 64 clicks a prompt | 14 | new ability `max_points`; the page stops there and says so. Never drops one |
| clicks and words together for a subject | one or the other | refuses with a sentence |
| words, 200 characters | 512 bytes | checks the bytes |
| words | several candidates | takes the best one |
| nothing found | no candidate | `seen: null` |
| busy | `QUEUE_FULL`, `CLIENT_IN_FLIGHT_LIMIT`, `MODEL_LOADING`, `MEMORY_BUDGET`, `ENGINE_NOT_READY` and the like, with `RetryInfo` | `Busy` with their delay; "the model is loading" is its own sentence |
| not able | `TASK_DISABLED`, `TASK_NOT_BUILT`, `MODEL_NOT_INSTALLED`, `PROMPT_NOT_SUPPORTED`, `MODEL_UNKNOWN` | `Unavailable` |
| wrong secret | `CREDENTIALS_REFUSED` | says which setting to check |

Decide by code and reason, never by the message text. An unknown reason goes by its code.

**One path in the end.** The HTTP adapter of contract 13 stays while the browser tests' stand-in needs it, because
their fake cannot follow. When it can, the end-to-end tests use a stand-in that speaks their contract, and
`service.rs` and section 2 of contract 13 go.

### B4. Phases

| Phase | Plan 12 | When |
| --- | --- | --- |
| B-1 Click and see, on the real contract | C | **now**, against the fake; the live run needs a card |
| B-2 Cut a range for sending | part of B and D | **now**, needs nobody |
| B-3 Keep in frame | B | **now**, against the fake; live when they release clips |
| B-4 Follow the mask | D | **waits** for `TrackMasks` in their contract and fake, then on the card |
| B-5 The assistant's `mask_subject` | after A | waits for B-4 |
| B-6 Brush, finer edges, cut-out with alpha | E | waits for B-4, except the brush |

"Now" means that nothing technical blocks it. The owner's order still puts masks after the current release.

#### B-1. Click and see (M, Opus)

`vision.rs` with `abilities` and `find`; settings, overlay, docs. `follow` answers "cannot follow yet". The page must
show a found mask and say why **Follow** is off, instead of failing on the press. The switch to this adapter is the new
address in Settings. Without it nothing changes.

- **Red first, `unit`:** against our own in-process fake built from the copied contract (tonic's server is a test
  feature already): columns before rows, a 15th click, a box refused, each busy reason with its delay, a wrong secret,
  a mask of another size than the picture. Page: **Follow** off with its reason.
- **By hand, once:** the same tests' requests against `op-vision-fake`, built from an export of their pinned commit,
  never in their checkout.
- **Gate M1, live:** on their install with SAM 3, a card booked over relay: a click, a second click that corrects, a
  click to leave out, a word, on three clips of ours, one of them rotated phone footage. Write down the time from click
  to tint. New spec `live-masks.spec.ts`, `e2e` tier, behind its own switch.

#### B-2. Cut a range for sending (S, Sonnet)

One function that both B-3 and B-4 need: a small video of the asked range, below the byte limit, with a map back to
the source.

- FFmpeg cuts and scales to at most 1080 lines, H.264, **every frame kept with its own time**, rotation applied. The
  model sees about 1008 x 1008 pixels of a frame, so more is wasted.
- The answer's frames are matched to the source's frame list by time; a missing or extra frame fails the job, as
  `masks/matte.rs` does today. Masks are drawn at the cut's size and scaled to the displayed size by FFmpeg.
- When both apps see the same mount, their file key saves the cut. Later, if it matters.
- **Red first, `unit`:** uneven frame times, a file that does not start at 0, B-frames at the cut, a rotated file.

#### B-3. Keep in frame (M, Opus)

Click a person, and the clip's framing follows them, from `AnalyzeVideo` with `detect` and `tracks`. No mask needed.

- The track is the one whose box holds the click at that time; when none does, say what their model can detect.
- The boxes become **a few smoothed position keys** inside the picture's edges, proposed as a change to review. A lost
  track holds its place; it never jumps.
- The adapter gets a second small trait; it is not a mask.
- **Red first:** `unit` for choosing, smoothing, edges and a gap; `e2e` with a stand-in that answers moving boxes, on a
  9:16 canvas. **Live:** with clips switched on at their side.

#### B-4. Follow the mask (L, Opus)

**Starts:** `TrackMasks` is in their contract and their fake answers it. **Ships:** when gate M passes.

- `follow` sends B-2's cut and the prompts. Frames of a backward run arrive last first: keep their run lengths and turn
  them round. `done` with another stop than complete becomes `CutShort` with their next time.
- **Corrections at several times**, while a call takes one: split the range at the corrected frames, follow from each
  to the next, join. Kept parts are not asked again (`masks/keep.rs`). The page needs no change.
- **Words in a follow:** ask one frame with the word, then follow from a point inside the mask that came back.
- Cancel closes the stream. A click elsewhere must still be answered while a follow runs.
- **Red first, `unit`:** order for back and both, a cut-short end, a joined range with no frame twice or missing, a
  hidden subject that comes back. **`e2e`:** today's `masks.spec.ts` on the new contract.
- **Gate M** (plan 07): three clips (one person, two crossing, one who leaves and returns); cut out, blur behind, trim,
  double speed, export; look at edges frame by frame. Record seconds per second of film and card memory. **The owner
  looks at the result and decides whether the edges are good enough to call it done.**

#### B-5. The assistant (M, Sonnet)

A tool `mask_subject` in `cutroom-mcp` (a clip, a word, cut out or limit effects) that starts the same job and
proposes the change; a skill that says when a mask helps and when it does not. `unit` for the tool, then one live run
with a real model.

#### B-6. Later, each on its own

| Item | Where | Waits on |
| --- | --- | --- |
| Brush: add or take away by hand | here: it edits our own mask frames | nothing technical; more useful after B-4 |
| Finer edges on small subjects | theirs (`msk-window`), or a crop we send | B-4 |
| Hair and soft edges | theirs, an edge model (plan 12 §4) | their choice |
| Cut-out as ProRes 4444 with alpha | here: a new export; FFmpeg's `prores_ks` writes it | the matte engine, so any time after B-4 |
| A box to pick | theirs | the library change, or SAM 2.1 |

### B5. Asks to OpenProcessor

1. Tell us when the branch with `SegmentPrompt` is pushed and its fields will stay, so that the copied contract can be
   pinned to a commit others can fetch.
2. Put `TrackMasks` into the contract **and the fake** before the engine serves it; that alone starts B-4.
3. Their speed for one followed subject on a 12 GB and a 48 GB card.

### B6. Licence and privacy

SAM 3's weights come under Meta's SAM License. Whoever installs OpenProcessor's segmenter accepts it there; we ship and
download nothing. Our mask settings and `docs-site/docs/user-guide/masks.md` name the model and link the licence.
Frames and clips go only to the address the user named, only for the clip they picked, and are never logged.

---

## Both parts

### Standards and how each is checked

| Rule | Applies to | Check |
| --- | --- | --- |
| `rules/rust.md` | supervisor, adapter, desktop crate | fmt, clippy, doc and deny hooks; the desktop crate has its own |
| `rules/api.md` | new settings and abilities, deadlines on every call | the committed `openapi.json` test, `npm run gen:api` |
| `rules/svelte.md` | mask page, settings cards | `npm run check`, Vitest, a look in the browser |
| `rules/docker.md` | the vision overlay, files taken from an image | pinned by digest; `scripts/compose_config.sh` |
| `rules/database.md` | not touched: settings use the store that is there | none |
| Documented parts before our own | A-2 the image's layout, A-4 the engine's own commands, B-3 to B-4 generated clients, FFmpeg | review |

One lane, one worktree; engine, desktop builds, `e2e` and cards only in the wave (skill `lane-waves`). Desktop builds
use the skill `tauri-desktop`.

### What needs a person or hardware

| What | For |
| --- | --- |
| Ubuntu 24.04 and a second Linux with a screen and a microphone | A-1, A-4 |
| A Mac with Apple silicon, one that never ran the app, Final Cut | A-3, A-7 |
| A Windows 11 machine, best with an NVIDIA card | A-3, A-6 |
| An NVIDIA card on Linux | A-2 (Vulkan against CUDA), A-5 |
| A card with 4 GB free, an OpenProcessor install with SAM 3, a client made by its operator | gates M1 and M |
| The owner's eye | the engine's figures (A-4), mask edges (gate M), "Linux is stable" |

### Questions for the owner

Each has a default, so nothing waits for an answer.

1. **What comes first after the current release?** Default: B-1 to B-3 and A-2 side by side, since they touch
   different files; then A-1.
2. **May the app download the headless browser (283 MB) on first use** instead of shipping it? Smaller package, but
   captions then need the internet once. Default: no, ship it.
3. **Are the AppImage (917 MB) and an Intel Mac build wanted?** Default: keep the AppImage if A-2 brings it near the
   deb, else offer the deb alone; no Intel build.
4. **Live words only with an NVIDIA card at first: is that worth building**, or should they wait for every system?
   Default: build them once OpenTranscribe opens the session.
5. **May masks ship when only clicks on one frame work (B-1)?** Default: no; merged but not announced until following
   works.
6. **When is signing worth its yearly cost?** Default: when the first macOS or Windows package is to be given to
   others.

## C. Sources and what was not checked

Read 2026-12-29. Tauri pages are the version 2 docs; the app pins `tauri` 2.13.1 and its CLI 2.13.1.

- Tauri: [sidecars](https://v2.tauri.app/develop/sidecar/), [resources](https://v2.tauri.app/develop/resources/),
  [macOS signing](https://v2.tauri.app/distribute/sign/macos/),
  [Windows signing](https://v2.tauri.app/distribute/sign/windows/),
  [Windows installer](https://v2.tauri.app/distribute/windows-installer/),
  [AppImage](https://v2.tauri.app/distribute/appimage/), [Debian](https://v2.tauri.app/distribute/debian/).
- Node 24: [single executable applications](https://nodejs.org/docs/latest-v24.x/api/single-executable-applications.html),
  "Platform support".
- Apple:
  [notarizing before distribution](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).
  Microsoft: [Artifact Signing FAQ](https://learn.microsoft.com/en-us/azure/artifact-signing/faq).
- NVIDIA: [CUDA licence](https://docs.nvidia.com/cuda/eula/index.html), Attachment A, seen through a search summary only.
- OpenTranscribe `release/v0.7.0` at `12954d8367`; its local image `opentranscribe-engine-lite:v0.7.0` of 2026-12-21,
  which may differ from what it releases. OpenProcessor `int/engine-speed` at `e51f678dc4`, and its plan 39.

**Not checked:** a build of the engine on any system but Linux; the size of the pruned engine packages; why the
AppImage is so large; whether Vulkan is as fast as CUDA; whether the engine accepts the distribution's FFmpeg; whether
its decoder sandbox works outside a container on a desktop kernel; SAM 3's following on any card of ours;
OpenProcessor's figures, which are from its notes.
