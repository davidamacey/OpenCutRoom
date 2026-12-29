# OpenCutRoom: build plan, phases 2–5 as lanes

**Status (2026-12-28):** built (released from 0.1.0). The HTTP surface below is the first plan; the routes there are now are in [the API reference](../../docs-site/docs/api-reference/routes.md).

Version 1, 2026-12-22. Executes [`00_plan.md`](00_plan.md) §7 phases 2–5 with the `lane-waves` process (standard 06).
Each lane card below is complete enough for a fresh agent: it names the files the lane owns, the contracts it reads,
the steps and the check that ends it.

**Owner direction (2026-12-22):** build every phase now, before gates G1/G2. Code first, with light checks in lanes.
Heavy builds (Docker, Tauri, full suites) happen in the waves, one at a time, because the Linux build host is shared and loaded.

## 1. Corrections to 00_plan from reading the sources

From `.claude/work/contracts/suite.md` and `scarlet.md` (local notes, read 2026-12-22, file:line inside):

| # | Plan said | Source says | Change |
| --- | --- | --- | --- |
| C1 | OP ingest needs `library.write` (§4.4) | `POST /curation/projects/{p}/ingest/bulk` needs **`curation.write`** (`OP/src/routers/_access.py:423-450`) | Ingest uses a person's `op_` key with `curation.write`; reads need `library.read` + `curation.read` |
| C2 | household read-only token | not built (`open-suite/docs/plans/service-access.md` §14) | Settings takes a person's key |
| C3 | "only confirmed people" | OP doesn't say whether a face-to-person link was confirmed by a person (suite §1.6) | Use only named people and say so in the UI; revisit when OP exposes the flag |
| C4 | engine on loopback, killed on exit | `--solo` stops when its **stdin closes** (`apps/server/src/cli.ts:245-250`) | The supervisor holds stdin open and closes it as the first stop signal |
| C5 | `cutroom-mcp` adds tools via env | the agent host strips `SCARLET_*` from the CLI env (`apps/agent/src/runners/types.ts:41`); MCP gets `SCARLET_*` it composes itself | `cutroom-mcp` reads `CUTROOM_API_URL` and `CUTROOM_API_TOKEN` (UNVERIFIED that they pass through Claude Code; fallback: a config file at a fixed path under `SCARLET_HOME`) |
| C6 | the engine writes the handoff | the engine returns `{files:[{path,text}\|{path,source,size}]}`; **the caller writes** (`apps/server/src/services/handoff.ts:1-4`) | `cutroom` writes the folder; `folder` passed to the engine is the path as the Mac sees it |
| C7 | transcription adapter by env | chosen in settings: `transcription.localModel="custom"`, `whisperCppPath=<adapter>` (scarlet §6) | `cutroom transcribe` is installed as that path; whisper.cpp-style JSON with ms offsets |
| C8 | skills added beside Scarlet's | `SCARLET_SKILLS_SEED` **replaces** the seed folder (`cli.ts:134-141`) | `cutroom` builds a merged copy (Scarlet's `skills/` + ours) at start and points the seed there |
| C9 | Hearth: cancel, progress | no cancel route; progress only 0 or 100; files about 1 h and lost on restart (suite §2.4) | A cancelled job stops polling and discards the result; copy the file at once |

## 2. Shared seams (written before the lanes, owned as noted)

| File | What | Owner after wave A |
| --- | --- | --- |
| `frontend/src/lib/api/transport.ts` | the only place that knows the server address | player-review |
| `frontend/src/lib/engine/client.ts` | `engine: ScarletClient` at `/engine`, no token | player-review |
| `frontend/src/lib/engine/events.svelte.ts` | one WebSocket, `subscribe(projectId)`, `on(listener)` | player-review |
| `frontend/src/lib/editor/session.svelte.ts` | `EditorSession` (project, timeline, playhead, selection, range, `seek`) in context | player-review |
| `frontend/src/lib/components/{timeline/Timeline,chat/ChatPanel,transcript/TranscriptPanel}.svelte` | stubs with no props (they read the session) | the lane named in the stub |

A lane that needs a change to a seam it doesn't own adds what it needs in its own files and says so in the hand-back.

## 3. cutroom HTTP surface (contract for every lane)

All JSON; errors `{"error":{"code","message"}}`; lists `{"items":[...],"next_cursor":string|null}` with `?cursor=&limit=`
(limit 1–200, default 50). Public ids are UUIDs. Long work is a job (`202 {"job": Job}`).

| Route | Lane | What |
| --- | --- | --- |
| `GET /healthz` | server | 200 when the engine is ready |
| `POST /auth/login` `{password}`, `POST /auth/logout`, `GET /auth/session` | server | session cookie (web); desktop uses the one-time `?access=` token |
| `GET,POST,... /engine/*`, `GET /engine/ws` | server | proxy to the engine with the editor token (Bearer; `?token=` on `/ws`) |
| `GET /api/status` | server | engine, assistant host, suite reachability, versions |
| `GET /api/settings`, `PATCH /api/settings` | server | cutroom settings (suite URLs, keys write-only, Final Cut path map, films dir); never returns a key |
| `GET /api/assistant`, `PATCH /api/assistant` | server | providers view (Claude signed in, local model URL and inputs); restarts the host on change |
| `POST /api/assistant/claude-login` `{action: start\|code\|cancel, code?}` | server | the Claude sign-in flow, as `webhost/serve.mjs` |
| `GET /api/files?dir=` | server | browse the media roots (read-only), for import by path |
| `GET /api/jobs`, `GET /api/jobs/{id}`, `POST /api/jobs/{id}/cancel` | server (core) | durable jobs |
| `GET /api/op/projects`, `GET /api/op/projects/{id}/items`, `GET /api/op/moments?q=`, `GET /api/op/people` | suite | OpenProcessor pull (privacy rules applied) |
| `POST /api/projects/{pid}/pull` `{op_project?, item_ids?}` | suite | job: copy originals into the import folder, import into the engine project |
| `GET /api/gen/models` | gen | from Hearth `GET /v1/hearth/status`, never hard-coded |
| `POST /api/projects/{pid}/gen/image` `{prompt, size?, model?}` | gen | job → media id in the project |
| `POST /api/projects/{pid}/gen/video` `{prompt, seconds, size?, model?, from_frame?: {media_id?, version?, time}}` | gen | job → media id; i2v from a timeline frame |
| `GET /api/projects/{pid}/takes?clip=` , `POST /api/projects/{pid}/takes/{take}/use` | gen | takes per clip; "use" proposes a timeline change through the engine |
| `POST /api/projects/{pid}/exports/film` `{version, quality: compressed\|high\|original, ingest: bool}` | exports | job: render, copy to the films folder, sidecar JSON, OP ingest |
| `POST /api/projects/{pid}/exports/handoff` `{version, processed_audio: bool}` | exports | job: engine handoff, write the folder, rewrite media URLs to the Mac path |
| `GET /openapi.json` | server | generated from code (`utoipa` or `aide`, server lane picks and cites) |

The frontend's types for `/api` are generated from `crates/cutroom-server/openapi.json` (committed) by `npm run gen:api`.

## 4. Waves and lanes

```text
wave A (phase 2)   server ─┬─ player-review ─┬─ timeline ─┬─ chat-transcript         → merge, wave run, tag wave-a
wave B (3 + 4)     suite ──┴─ exports ───────┴─ gen ──────┴─ mcp-settings            → merge, wave run, tag wave-b
wave C (5)         desktop ── release round (both builds)                            → v0.1.0 after owner OK
```

Wave B starts after wave A is merged (it builds on `cutroom-core`'s jobs and the server's router). Lanes in a wave
own disjoint files; the coordinator wires routers and pages at merge.

Common to every lane (put in each brief):

- Worktree `<repo>/.claude/worktrees/<lane>` on branch `lane/<lane>`; never push, merge or stash.
- Rust: `CARGO_TARGET_DIR=<repo>/.claude/tmp/cargo-target/<lane>`; `nice -n 19 cargo ... -j 4`.
- Node: use the main checkout's `node_modules` (`frontend/node_modules`, `cutroom-mcp/node_modules`) through the links
  the coordinator made; never `npm install` in a worktree.
- Light checks only: `cargo check`, `cargo test -p <crate>` for unit tests, `cargo clippy -p <crate>`, `cargo fmt`;
  `npm run check`, `npx vitest run <files>`, `npx eslint <files>`. No Docker, no engine runs, no Playwright.
- Copy from Scarlet only framework-free files from `apps/web/src/lib` at the pinned tag, unchanged, with line 1:
  `// Copied from Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors), apps/web/src/lib/<file> at v0.1.1683.`
  A copy that must change is listed in `engine/copies_changed.txt` with the reason.
- Read the sibling checkout with `git -C ../scarlet show v0.1.1683:<path>`; never change that repo.
- Hand-back per the template, with the corner-cut checklist.

### Lane `server` (Rust: `cutroom-core`, `cutroom-engine`, `cutroom-server`)

**Goal:** `cutroom serve` runs the engine and assistant host, serves the page behind a login, proxies the engine
(HTTP and WebSocket), and offers the server half of §3 except suite, gen and exports.

**Owns:** `crates/cutroom-core/`, `crates/cutroom-engine/`, `crates/cutroom-server/`, `Cargo.lock`.
**Reads:** `contracts/scarlet.md` §0–1, §4; `.claude/tmp/spikes/cutroom/src/` (S1 spike: supervisor and proxy that
work, rewrite to the standards); `../scarlet` `feat/web-host:webhost/serve.mjs` and `nginx.conf` (what
the web host does that we replace); `claude-setup/rules/{rust,api,database}.md`.

**Do:**

1. `cutroom-core`: `Config` from env (`CUTROOM_*`, see `docker-compose.yml`, `.env.example`), `Error` (thiserror),
   SQLite store (rusqlite, bundled; WAL; a bounded pool; migrations with a maintained crate, chosen from docs.rs and
   cited; tables `settings`, `jobs`, `takes`, `suite_links`; integer keys, UUID public ids; keyset paging), `Jobs`
   (durable rows, a bounded semaphore per kind, cancel token, progress, restart marks running jobs failed). A
   query-plan test per query (`EXPLAIN QUERY PLAN` uses the index). Since 2026-12-28 the server build is to keep this
   store in PostgreSQL, the desktop and standalone builds in SQLite: [`15_postgresql_plan.md`](15_postgresql_plan.md).
2. `cutroom-engine`: supervisor (C4; ready line never logged; backoff; graceful stop: close stdin, SIGTERM, then kill;
   child I/O on tasks, bounded); `--import-dir` = media root, `--export-dir` = exports dir; env: `SCARLET_DATA`,
   `SCARLET_HOME`, `SCARLET_SAMPLE_DIR`, `SCARLET_SKILLS_SEED` (C8 merged copy), telemetry off. Assistant host:
   `agent connect --server --token-file --name server`, then `agent start` with `SCARLET_MCP_CLI` = `CUTROOM_MCP`;
   restart on settings change. Local model: an in-process proxy that adds `input_modalities` to `/v1/models` (the
   `LMSTUDIO_HOST` trick in `serve.mjs`), so a vLLM Glimmer appears as LM Studio. Typed engine client for the few
   routes Rust calls (project info, import media, request render and wait, handoff) with timeouts.
   `cutroom transcribe` subcommand (C7): read the 16 kHz WAV, post to the OpenTranscribe engine
   (`contracts/suite.md` §3: multipart, `timestamp_granularities[]=word`, Bearer), write whisper.cpp-style JSON with
   ms offsets (scarlet §6). Settings tell the engine to use it.
3. `cutroom-server`: `serve(config, listener, shutdown)`; login (one password, argon2 or a constant-time compare of a
   SHA-256 as the web host does, 1 s delay on failure, HttpOnly SameSite=Strict cookie, sessions survive restart);
   desktop `access_token` mode; foreign-Origin refusal; `/engine/*` streaming proxy and `/engine/ws` WebSocket proxy
   (axum `ws` + `tokio-tungstenite`, version pinned); static files with SPA fallback; `/api/status`, settings,
   assistant, claude-login, files, jobs routes; OpenAPI generated and written to `crates/cutroom-server/openapi.json`
   by a test that fails when stale. Each later lane's crate exposes `pub fn router() -> Router<AppState>`; leave the
   merge points as one `Router::merge` call per crate in `app.rs`.
4. `main.rs`: subcommands `serve` and `transcribe`.

**Done when:** `cargo test --workspace` (unit), clippy `-D warnings`, fmt clean; a unit test proves the proxy adds the
token and strips Cookie/Origin; a test proves the ready line is never logged; a test drives the supervisor with a fake
engine script (prints the ready line, exits on stdin close). Pending wave run: the real engine in the container.

### Lane `player-review` (frontend: shell pages, player, review, media bin)

**Goal:** open a project, play the cut with Scarlet's stream player, review AI changes (Before/After, Keep, Revise,
Reject), and manage media (import by server path or upload).

**Owns:** `frontend/src/lib/{api,engine,editor,scarlet,player,review,media}/`, `frontend/src/lib/components/{player,
review,media,projects}/`, `frontend/src/routes/+page.svelte`, `frontend/src/routes/p/[id]/+page.svelte` (editor layout:
media bin and takes left; player and review centre; chat right; timeline bottom; it imports the three stub panels),
`frontend/src/routes/login/`.
**Reads:** `contracts/scarlet.md` §3.1–3.6, §2; S1 page `.claude/tmp/spikes/page/src/` (what worked);
Scarlet `apps/web/src/components/{player,review}/` (behaviour to rebuild in Svelte; React code is not copied);
`frontend/src/lib/designRules.scan.test.ts` rules.

**Do:** copy `cutStream.ts`, `videoRequests.ts`, `playbackFragments.ts` (and other framework-free helpers you need) to
`src/lib/scarlet/`; a `src/lib/scarlet/client.ts` stand-in that re-exports `engine` as `api` plus `loggedFetch` and
`readLoggedBody`; `playbackLog.ts` stand-in. Projects page (list, new, sample, delete with confirm). Editor page
creating the `EditorSession`. Player component (transport, J/K/L and space, frame step, time display, follows
`session.playhead`). Review list (Needs review, Working, Done) with cards: label, reason, ranges, Before/After played
by `openCutStream` with a loop range (`ChangeClip.tsx` logic), Keep/Revise (text)/Reject; outcomes shown
(`ApproveResponse.outcome`). Media bin: list media with state, import by server path (`/api/files` picker, then
`engine.importMedia({path})`), upload, wait for ready. Login page posting `/auth/login`.

**Done when:** `npm run check`, unit tests for the pure helpers (review ordering, time formatting), design-rule scan
green, eslint on touched files. Pending wave run: Playwright at desktop and 430 px; plays the sample in Chrome.

### Lane `timeline` (frontend)

**Goal:** a runes timeline on Scarlet's `Clip` schema: 2 video, 1 caption, 2 audio tracks to start; select, move,
trim (ripple, roll, slip, slide), split, delete, snap, zoom; waveforms; caption track; edits go to the engine as ops
and undo is the engine's history.

**Owns:** `frontend/src/lib/timeline/`, `frontend/src/lib/components/timeline/`.
**Reads:** `contracts/scarlet.md` §3.3–3.4, §3.9; `../run_ltx2/frontend/src/lib/timeline/{snap,overlap,
linked,srt}.ts` (port with tests); Scarlet `packages/timeline/src/{ops,time,timelineSchema}.ts` (import, don't copy);
Scarlet `apps/web/src/components/timeline/` (behaviour).

**Do:** port the run_ltx2 math with Vitest tests first; `Timeline.svelte` (replaces the stub) with ruler, tracks,
clips, playhead bound to `session.playhead`/`seek`, selection into `session.selectedClipIds`, in/out into
`session.range`; drag interactions produce ops and save through the client's save call with the current version
(three-way merge is the engine's); waveform from `engine` waveform route; filmstrip thumbnails; undo/redo via the
engine's version history; keyboard (B blade, delete, ripple delete, I/O). No canvas dependency beyond 2D.

**Done when:** unit tests for snap, overlap, linked selection, trim math and op building; `npm run check`; scan green.

### Lane `chat-transcript` (frontend)

**Goal:** chat with the assistant (`/skill` completion, queued requests, threads, questions with choices) and a
transcript view with search and strike-to-cut.

**Owns:** `frontend/src/lib/chat/`, `frontend/src/lib/transcript/`, `frontend/src/lib/components/{chat,transcript}/`.
**Reads:** `contracts/scarlet.md` §3.7–3.8, §2, §7; Scarlet `packages/shared/src/skillCommands.ts` (import);
Scarlet `apps/web/src/components/{chat,transcript}/` (behaviour).

**Do:** `ChatPanel.svelte`: thread list and messages from `tasks(P,…,"conversation")` and `task.event` events;
composer with `/` skill menu (`skills()`), sends `createTask` with `instruction`, `context.skillIds`, playhead time
and range from the session; queued and running states; cancel; questions (`waiting_for_user`) with choice buttons
→ `answerTask`; links from a message to its change. `TranscriptPanel.svelte`: words of the source media or the cut,
click to seek, search (`searchTranscript`), select words → "cut these" creates an edit (a task with the range, or a
direct `rippleDelete` op through the timeline's save; pick the engine's own dialogue route if it has one).
Transcript text is untrusted: render as text only.

**Done when:** unit tests for the skill-menu filter and word-range math; `npm run check`; scan green.

### Lane `suite` (wave B; Rust `cutroom-suite` + frontend album pull)

**Goal:** new project from an OpenProcessor album or moments search; people list; deep link `/open`.

**Owns:** `crates/cutroom-suite/`, `frontend/src/lib/suite/`, `frontend/src/lib/components/suite/`,
`frontend/src/routes/open/`.
**Reads:** `contracts/suite.md` §1 (all), §0; `run_openwebui` `docs/design/video_studio_plan.md` §5 summary in suite
§1.10.
**Do:** OP client (reqwest, timeouts, `op_` Bearer, keyset paging per §1.2, `mark_seen=false` on memories);
privacy (place names only, never coordinates; only named people; footage leaves only when picked); pull job: fetch
originals (§1.7) into `<data>/imports/<project>/`, then `engine.importMedia({path})`; record `suite_links`;
`OP TimelineDocument` (`memory_timeline/1`, §1.9) → an initial timeline proposal; routes in §3 via
`cutroom_suite::router()`. Frontend: "From album" dialog on the projects page (album list, item grid, select),
`/open?asset=&t=&end=` creating or opening a project at that moment.
**Done when:** unit tests for paging, privacy filters (coordinates dropped), TimelineDocument mapping; wiremock-style
tests with recorded JSON shapes from the contract.

### Lane `exports` (wave B; Rust module in `cutroom-engine`/`cutroom-server` + export page)

**Goal:** export page: MP4 presets → films folder → OP library ingest; Final Cut handoff with path rewrite; SRT/VTT.

**Owns:** `crates/cutroom-server/src/exports/`, `crates/cutroom-suite/src/ingest.rs` (coordinate with suite at merge:
one function `ingest_folder`), `frontend/src/routes/p/[id]/export/`, `frontend/src/lib/components/export/`.
**Reads:** `contracts/scarlet.md` §3.10 (C6); `contracts/suite.md` §1.8.
**Do:** film job: `requestRender(kind full|export, quality, version)`, wait on render, copy `/renders/:id/file` to
`<films>/<project name> <date>.mp4` (never into photo folders), sidecar JSON (sources, versions), ingest if a key with
`curation.write` is set, else leave for OP's scan. Handoff job: call `handoff(P, version, folder=<mac path>)`, write
text files and copy sources under `<exports>/<base>/`, delete staging. Settings: `fcp_path_from` → `fcp_path_to`.
Captions: links to the engine's `.srt`/`.vtt` routes. Export page with job progress.
**Done when:** unit tests for the path rewrite, file naming, sidecar; a test with a fake handoff response writes the
expected tree in a temp dir.

### Lane `gen` (wave B; Rust `cutroom-gen` + Generate page)

**Goal:** generate images and videos through Hearth by button and by chat tool; takes per clip; gap fill.

**Owns:** `crates/cutroom-gen/`, `frontend/src/routes/p/[id]/generate/`, `frontend/src/lib/{gen,takes}/`,
`frontend/src/lib/components/{gen,takes}/`.
**Reads:** `contracts/suite.md` §2 (C9); LTX-Desktop `../run_ltx2/reference_repos/LTX-Desktop`
(generate page UX, queue, takes, gap fill; ideas only, Apache-2.0 header if any JSON is copied).
**Do:** `GenerationProvider` trait with capabilities (`t2v`, `i2v`, `image`, `image_edit`); Hearth provider (status
→ models; images via the swap server; videos via the gateway multipart `model/prompt/seconds/size/input_reference`;
poll with a timeout; copy the file at once; one-sentence errors); i2v frame from `engine` frame URL at a timeline time;
result into `<data>/generated/<project>/`, imported into the engine project; a take row links clip id → media ids.
Gap fill: frames either side of a gap → i2v prompt. Generate page: form (prompt, enhance, duration, size, model from
status), queue with retry and cancel, assets panel; take switcher in the media bin area (component only; the page
wires it).
**Done when:** unit tests for the Hearth request building and status parsing (shapes from the contract), take
selection rules.

### Lane `mcp-settings` (wave B; `cutroom-mcp`, skills, settings page)

**Goal:** the assistant sees Scarlet's tools plus ours; our skills ship; the settings page configures models and
suite connections.

**Owns:** `cutroom-mcp/`, `skills/`, `frontend/src/routes/settings/`, `frontend/src/lib/components/settings/`.
**Reads:** `contracts/scarlet.md` §4–5, §7 (C5, C8); §3 above for `/api` routes.
**Do:** `cutroom-mcp/src/index.ts`: repeat the ~40 lines of Scarlet's `packages/mcp/src/cli.ts` setup (client, ctx),
`createScarletMcpServer`, then `registerTool` for `list_creative_models`, `generate_image`, `generate_video`,
`find_moments`, `list_people` (zod from `zod/v3`), each a thin call to `cutroom /api` with a timeout; results return a
media id so the model places it with Scarlet's tools. Skills `family-film` and `fill-gap` in Scarlet's header format.
Settings page: assistant (Claude sign-in flow, local model URL and inputs), suite connections (URLs, keys
write-only, reachability), Final Cut path map, films folder; greys out what is unreachable.
**Done when:** `tsc` clean; a unit test lists the tool names; settings page `npm run check`.

### Lane `inspector` (added 2026-12-22: effects, audio and mixes UI)

**Goal:** everything Scarlet's clip model and engine can do to picture and sound is reachable without chat.

**Owns:** `frontend/src/lib/{inspector,mixes}/`, `frontend/src/lib/components/{inspector,mixes}/`.
**Reads:** Scarlet `packages/timeline/src/{timelineSchema,ops,captions}.ts` (MediaClip fields: volume and keyframes,
fades, speed and speed keyframes, reverse, freeze frame, transform, mask, keyframes, opacity, blend mode, effects[],
transitionIn, splitEdit; caption styles), `contracts/scarlet.md` §3.3–3.4, §3.11 (transitions, LUTs), the client's
branch/mix calls (`branches`, mixes per aspect).
**Do:** `ClipInspector.svelte` (reads `session.selectedClipIds`; edits save as `updateClip` ops through the same
`proposeChangeSummary({autoApprove:true})` path the timeline uses — import the timeline lane's save helper from
`#lib/timeline/`, don't duplicate it); sections: Audio (volume, keyframes, fades, mute, loudness target, duck under
speech via the `duckUnderSpeech` op, clean-up through the engine's audio clean route if it has one), Picture
(transform, crop, opacity, blend, speed/reverse/freeze, colour match, LUT pick from the engine's list), Transitions
(pick from the engine's packs), Captions (style editor for the caption track). `MixesBar.svelte`: list mixes
(branches), make a 9:16 / 1:1 / 4:5 mix from the main cut, switch between them. Both are components the editor page
places (report it).
**Done when:** unit tests for the op builders and value clamps; `npm run check`; design scan green.

### Lane `audio-voice` (added 2026-12-22: OpenAudio and OpenSpeakers)

**Goal:** clean or separate a clip's sound with OpenAudio and add narration with OpenSpeakers, by button and by chat.

**Owns:** `crates/cutroom-suite/src/{openaudio,openspeakers,voice_routes}.rs` (no edit to its `lib.rs`; report the
`pub mod` lines), `frontend/src/lib/voice/`, `frontend/src/lib/components/voice/`, `cutroom-mcp/src/voiceTools.ts`
and its registration line in `cutroom-mcp/src/index.ts`.
**Reads (write your own contract notes to `.claude/work/contracts/audio.md` first):** `../OpenAudio`
(`CLAUDE.md`, backend routes for clean/denoise, stem separation, jobs, auth) and `../open_speakers`
(`docs/API.md`, TTS/voice routes, voices list, jobs, auth). Read-only.
**Do:** clients with timeouts and job polling; job bodies (plain async fns) for "clean this clip's audio" (export the
clip's source audio window from the engine, send to OpenAudio, import the cleaned WAV, propose replacing the clip's
audio) and "narrate this text" (voices from OpenSpeakers, never hard-coded; result WAV imported and placed on an
audio track at the playhead as a change to review); routes `/api/voice/*` and `/api/projects/{pid}/audio/clean`;
MCP tools `clean_audio`, `list_voices`, `narrate`. Frontend: narration dialog (text, voice, preview) and a
"Clean with OpenAudio" action component for the inspector.
**Done when:** unit tests for request building and response parsing against your contract notes.

### Lane `smart-edits` (added 2026-12-22: one-click AI edits seen in other editors)

**Goal:** the common AI edits are one click: remove silences, remove fillers and retakes, tighten pauses, make a
vertical short, highlight reel, beat-cut to music, B-roll from the OpenProcessor library, music under speech.

**Owns:** `frontend/src/lib/quick/`, `frontend/src/lib/components/quick/`, new folders under `skills/` (not the two
existing ones).
**Reads:** Scarlet `skills/*/SKILL.md` (which workflows exist: dialogue-pass, short, clips, highlight-reel,
music-under-speech, b-roll, punch-in, speed-through-waits) and the tool names in `packages/mcp/src/*-tools.ts`;
`contracts/scarlet.md` §3.7 (createTask with `context.skillIds`), §7; `.claude/work/research/market.md` §1
(auto-editor, MakeMyClip, OpenChatCut features).
**Do:** `QuickActions.svelte`: a panel of actions, each creating a task with the right Scarlet skill and context
(playhead, range, selected clips), showing progress and linking to the resulting change; options per action (target
length, aspect, aggressiveness) passed in the instruction. New skills in Scarlet's header format where Scarlet has
none: `beat-cut` (music_beats + cuts on beats), `broll-from-library` (our `find_moments` + import + B-roll
placement), `vertical-short` (9:16 mix + punch-in face tracking + captions), `tighten-pauses`. Report the component
for placement.
**Done when:** unit tests for instruction and context building per action; skills lint (header fields present, tool
names exist — test reads the real tool names).

### Lane `ai-providers` (added 2026-12-22: model sign-in and keys, web and desktop)

**Goal:** the owner can use the assistant with a Claude subscription, an API key or a local model, set up from the app,
in the Docker web app and in the Tauri app, with nothing hand-edited.

**Owns:** `crates/cutroom-engine/src/providers/` (new; no edit to `lib.rs`, report the `pub mod`), the settings page's
AI section `frontend/src/lib/components/settings/ai/` and the lines in `frontend/src/routes/settings/+page.svelte`
that place it.
**Reads:** `contracts/scarlet.md` §4–4.1 (agent host, `agent.json` providers, `briefTools`, images off); Scarlet
`apps/agent/src/{providers,runners/*}.ts` (how each CLI is found, what env each needs, how local providers are
offered); Scarlet `apps/desktop/src-tauri/src/` sign-in and provider commands (what the desktop offers, for parity);
`webhost/serve.mjs` on `feat/web-host` (Claude sign-in by code, `LMSTUDIO_HOST` proxy adding `input_modalities`);
Claude Code docs for `claude auth login` / `auth status` and `ANTHROPIC_API_KEY` / `ANTHROPIC_AUTH_TOKEN` (cite).
**Do:**

- Provider kinds, each with a status (configured, signed in, reachable, models) and a test button:
  - Claude subscription: the sign-in flow (start, show URL, paste code, done/failed), sign-out, status from
    `claude auth status`; the config dir is under the data dir.
  - Anthropic API key.
  - OpenRouter key.
  - Local model (Anthropic-style URL, model list, inputs text or text,image), offered as LM Studio through the
    modalities proxy.
  - Ollama URL; custom URL and key.
  - Installed CLIs detected with versions (claude, codex, agy, opencode); only Claude Code ships in the image.
- Keys stored 0600 in the data dir, never returned. The env and `agent.json` are composed for the agent host, which
  restarts on change.
- Default model per project and app-wide. Privacy: a cloud model is never chosen by default when a local one is set,
  unless the owner picks it (plan §1 privacy rule).
- Desktop: the same flows. The Tauri app finds the user's own CLIs on PATH and stores keys in its data dir.

**Done when:** unit tests for env composition per provider (no key leaks into the wrong provider), status parsing,
the sign-in state machine with a fake CLI script, privacy default rule; settings AI section `npm run check`.

### Lane `cutroom-tools` (added 2026-12-22: Open WebUI and suite tool server)

**Goal:** Open WebUI (and other Open* apps) can see what OpenCutRoom is doing and start basic work, without
becoming an editor: list projects, project status (media, pending reviews, running AI tasks and jobs with progress),
recent exports, start an edit request (text + optional skill), start a film export, get a share/open link.

**Owns:** `crates/cutroom-tools/` (new crate, member through `crates/*`), `docs/integrations/openwebui.md`.
**Reads:** Open WebUI's OpenAPI tool server docs (docs.openwebui.com, "OpenAPI Tool Servers"; cite the page);
`../run_openwebui` `feat/hearth` `docs/hearth_chat_tools.md` (how the owner's Open WebUI tools are
written and what they return); `contracts/scarlet.md` §3.1, §3.5, §3.7; §3 above.
**Do:** a separate OpenAPI document (`/tools/openapi.json`) with small, model-friendly operations and one-sentence
descriptions; Bearer auth with tool keys (create, list and revoke in settings: hashed at rest, scope `read` or
`read+run`); every response short and plain (names, states, counts, links), with no media or transcript text beyond a
short excerpt; rate limits and bounds; `pub fn router<S>()` with a small state trait (engine reads, job submit, task
create). Doc: how to add it in Open WebUI as a tool server, with a screenshot list of the expected tool names.
**Done when:** unit tests for the response shaping (no secrets, no coordinates, bounded lists) and key hashing;
the OpenAPI document test.

### Lane `desktop` (wave C; `apps/desktop/`)

**Goal:** the Tauri 2 app on Linux (then macOS on a Mac), from S7.
**Reads:** `docs/design/01_spikes.md` S7; `.claude/tmp/spikes/desktop/`; Scarlet `apps/desktop/src-tauri/
tauri.*.conf.json`, `apps/desktop/scripts/{fetch-ffmpeg,fetch-chrome}.mjs`.
**Do:** `cutroom_server::serve` in-process on loopback with a random token (as S7); engine sidecar from
`engine/prepare.sh --sea`, ffmpeg and Chrome from Scarlet's `fetch-ffmpeg.mjs` / `fetch-chrome.mjs` (Linux: system
ffmpeg as Scarlet's `.deb` does); the frontend build loaded through cutroom; app data under the OS data dir; tray-free
single window, menu with Settings and Quit, graceful stop (engine stdin closed, then SIGTERM); deb and AppImage
targets on Linux, `.app`/dmg config for macOS (built later on a Mac); settings fall back to Scarlet's
whisper.cpp when the OT engine is unreachable; `scripts/build_desktop.sh` doing the whole build.

## 5. Waves: what the coordinator runs

After merging a wave's lanes (`--no-ff`, one at a time, guards after each):

1. `engine/prepare.sh` if the pin moved; `npm ci` in `frontend/` and `cutroom-mcp/` if a lock file moved.
2. `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace --locked`.
3. `npm run check && npm test && npm run build` in `frontend/`; `npm run build && npm test` in `cutroom-mcp/`.
4. `.venv/bin/pre-commit run --all-files` (both stages).
5. `docker compose build` (background, niced host), `docker compose up -d`, health, then Playwright and the engine
   contract tests (00_plan §4.8) against :5673; a real look in Chrome on `DISPLAY=:11`.
6. Green: annotated tag `wave-a` / `wave-b`. Red: back to one lane.

## 7. Scarlet fixes (owner decision, 2026-12-22)

The owner cleared fixing Scarlet itself for bugs and for features a regular video editor should have. This relaxes
"patching Scarlet is a last resort" for those two cases only.

- **Where:** branch `opencutroom/fixes-<tag>` in the Scarlet checkout, from the pinned tag. Its worktrees go under
  `<scarlet>/.claude/worktrees/`. The owner's `feat/web-host` branch is never touched.
- **What ships:** one commit per fix, with a test where Scarlet has a test for that area. Each fix is exported with
  `git format-patch` into `engine/patches/NNNN-<slug>.patch`, which `prepare.sh` applies. Each patch names the bug or
  missing feature and how it was shown.
- **Upstream:** nothing goes upstream without the owner's OK. Fixes are written so they could go upstream: small,
  Scarlet's style, and Scarlet's tests pass.
- **Order:** an audit (`.claude/work/scarlet-audit.md`) comes first, then fix lanes by area. A pin change
  rebases the branch onto the new tag and regenerates the patches (`engine/scarlet_pin.md`).
