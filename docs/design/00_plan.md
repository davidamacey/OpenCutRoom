# OpenCutRoom: plan

**Status (2026-12-28):** binding. Phases 1 to 5 are built, with releases since 0.1.0; packages for Windows and macOS are built by the reader, none is published. The server build now keeps its own data in PostgreSQL ([plan 15](15_postgresql_plan.md)). What is left is in [the handoff](08_handoff.md).

Version 3, 2026-12-22. History:

- **Version 1** (commit `99249e4`) used a Python service beside Scarlet's engine.
- **Version 2**, never committed, ported Scarlet's engine to Rust.

**Owner decisions, 2026-12-22:**

- The name is **OpenCutRoom**.
- **Reuse as much of Scarlet's code as possible**, because it is MIT and already works.
- Write **Rust**, not Python, for anything new on the server, so it stays small and ready for a Tauri desktop app.
- Take ideas and features from the LTX editor.
- Generate images and video by tool calling against the local model, the way Hearth does in Open WebUI.

Nothing is built yet. Research behind this plan (local notes, not committed) is in
`.claude/work/research/{scarlet,ltx,suite,market}.md`. Paths outside this repo are written as sibling
checkouts (`../<repo>`).

## 1. What we are building

A self-hosted, AI-first video editor in the browser: a **Svelte 5** frontend in the Cropwright look, **Scarlet's
engine** doing the editing, and a **small Rust service** joining it to the Open* apps.

What you do with it:

- Bring footage, or pull an album from OpenProcessor.
- Ask for an edit in chat or with a skill (`/dialogue-pass`), and review each AI change against the original (keep,
  revise, reject).
- Ask the chat model for a clip or an image; it calls tools that generate them through Hearth.
- Export:
  - an MP4, which also goes into the OpenProcessor library by **library ingest**
  - captions
  - a Final Cut handoff (FCPXML plus media)

You can grade a clip's colour by hand (wheels, curves, hue bands, a colour selection, a tracked window and scopes;
owner, 2026-12-26). It is not Final Cut or Resolve: there is no node compositing and there are no plugins, and
finishing can still happen in Final Cut.

**Two builds from one codebase, both in 0.1 (owner, 2026-12-22):**

- a **Docker web app** on the home server
- a **Tauri desktop app**: Linux first, then macOS for the Mac with Final Cut

Same Svelte build, same Rust crates, same Scarlet engine. Only the shell and the transport module differ (§4.7).

## 2. Why this shape

- **Scarlet's engine is TypeScript on Node.js, not Python.** About 160k lines in `apps/server`, plus the render,
  timeline, MCP and agent packages, all MIT. The heavy work is done by native programs (ffmpeg with NVENC, whisper,
  ONNX), with Node coordinating them, so it is already fast. Porting it to Rust would take months and gain little
  speed. **We run it unchanged, pinned to one release tag.**
- **Rust only for what is new:** login and the proxy in front of the engine, starting and watching the engine, suite
  connectors, generation, library ingest and the Final Cut handoff. That is about 4–7k lines. The same crates go into
  the Tauri desktop build (§4.7), the way Scarlet's own desktop app runs this engine as a sidecar of a Rust host.
- **Transcription goes to OpenTranscribe's Rust engine** (`transcribe-app/engine`, branch `release/v0.7.0`):
  - `POST /v1/audio/transcriptions` with `timestamp_granularities[]=word` and `diarize`
    (`crates/ot-engine-server/src/http/openai/transcriptions.rs`, read 2026-12-22)
  - it also does word alignment, silence detection (VAD) and waveforms

  Scarlet accepts an outside transcriber through a small adapter program (`docs/transcription-models.md` in Scarlet),
  so Scarlet's code doesn't change.
- **No Python anywhere** in this repo.

## 3. What we take from each source

| Source | Reused as code | Reused as ideas | Left out |
| --- | --- | --- | --- |
| **Scarlet** (MIT, pinned tag) | The whole engine: `apps/server` (projects, versions, change review, render, export), `apps/agent` (assistant host), `packages/{timeline,render,mcp,shared}`, the 30 `skills/`. In the frontend: `@scarlet/shared` (typed `ScarletClient`) and `@scarlet/timeline` types imported directly, plus the framework-free `apps/web/src/lib` modules (79 of 116 files, about 14.7k lines, including the stream player `cutStream`, `fastFileStream`, `previewBuffer`), copied with the MIT notice | The React screens: rebuilt in Svelte with the same behaviour (review cards, chat, transcript, timeline, media bin) | React UI, Tauri commands (replaced as `webhost/shim/` shows), linked computers, Drive, YouTube, telemetry, updater |
| **LTX-Desktop** (v1.3.4, Apache-2.0) | Recipe JSON (`shared/{lora,ic-lora}-recipes.json`) when a provider supports it; `frontend/lib/timeline-import.ts` logic later (FCPXML import) | Generate page: text-to-video, image-to-video from a timeline frame, image, prompt enhance; queue with retry and cancel; assets panel; **takes** per clip with a switcher; **gap fill** from neighbour frames; regenerate from a clip; later keyframes, retake, extend | Electron, in-process PyTorch, model downloads, phone remote, legacy effects |
| **run_ltx2** (owner's Svelte port) | `frontend/src/lib/timeline/{snap,overlap,linked,srt}.ts`, with tests added | trim tools (ripple, roll, slip, slide), source monitor `<video>` pool, generation form markup | Python backend, Svelte 4 stores, undo, export task |
| **Scarlet `webhost/`** (owner's proof of concept) | `shim/*.ts` (stand-ins for Tauri in the browser), `seccomp.json`, the Dockerfile's runtime setup | nginx token injection and login: now done by the Rust service | `serve.mjs`: replaced by the Rust supervisor |
| **Hearth** (`run_openwebui`, `feat/hearth`) | none | The tool pattern (`docs/hearth_chat_tools.md`): read models from `GET /v1/hearth/status`, never hard-coded; start the job, poll with a timeout, copy the file at once (Hearth deletes after an hour); one-sentence errors | Open WebUI |
| **OpenAudio kit / Cropwright** | UI tokens, shell, components, design-rule guard (`research/suite.md` §1, "Files to copy") | none | photo-specific parts |

## 4. Architecture

```text
 browser (or a Tauri window later)
   │  one port :5673
   ▼
 ┌──────────────── cutroom (Rust, axum) ──────────────────────────────────────────┐
 │ login · static Svelte app · /engine/* proxy (adds the engine token) · WS proxy │
 │ supervisor: starts and watches the Scarlet engine and assistant host           │
 │ /api/*: generation, suite pull, library ingest, Final Cut handoff, settings    │
 │ Own store: jobs, takes, settings, suite links (never a copy of engine data)    │
 │ `cutroom transcribe`: Scarlet's transcriber adapter → OpenTranscribe engine    │
 └───────┬──────────────────────────────────────┬─────────────────────────────────┘
         │ loopback                             │ HTTP, keys stay on the server
         ▼                                      ▼
 ┌─ Scarlet engine (Node, unchanged) ─┐   Hearth: /v1/chat/completions (Glimmer, tools),
 │ projects, versions, change review, │           /v1/images/generations, /v1/videos,
 │ render (ffmpeg, NVENC), export,    │           /v1/hearth/status
 │ assistant host → Claude Code with  │   OpenTranscribe engine: /v1/audio/transcriptions
 │ Claude, or a local model ──┐       │   OpenProcessor: album pull, library ingest
 └────────────────────────────┼───────┘   OpenAudio, OpenSpeakers (later)
                              │ MCP (stdio)
                              ▼
            cutroom-mcp (small TS file): Scarlet's ~120 tools + our tools
            (list_creative_models, generate_image, generate_video, find_moments ...)
            whose work is done by calls to cutroom /api
```

### 4.1 Rust crates (`crates/`, one Cargo workspace)

| Crate | Concern |
| --- | --- |
| `cutroom-core` | config, typed errors, the app's own store: SQLite, and PostgreSQL for the server build ([plan 15](15_postgresql_plan.md)) (keys inside, UUIDs outside, keyset paging, query-plan tests), durable jobs with bounded lanes |
| `cutroom-engine` | supervises the Scarlet engine and assistant host (start, health, restart, graceful stop); a small typed client for the engine routes we call (import media, list projects, project info); the `transcribe` adapter |
| `cutroom-suite` | OpenProcessor (album, moments, people pull; library ingest), OpenTranscribe engine (words), later OpenAudio and OpenSpeakers |
| `cutroom-gen` | `GenerationProvider` with declared capabilities (`t2v`, `i2v`, `image`, `image_edit`, later `keyframes`, `retake`, `extend`); the Hearth provider; result copy-in and import into the project as a new take |
| `cutroom-server` | axum: login, static files, engine and WS proxy with token injection, `/api` routes, OpenAPI; `serve(config, shutdown)` so a Tauri app embeds it unchanged |

Pin the crate versions OpenProcessor pins where they overlap (`OpenProcessor/native/Cargo.toml`, read 2026-12-22):

- `axum =0.8.9`
- `tokio =1.54.1`
- `reqwest =0.13.5`
- `rusqlite =0.43.0`
- `serde =1.0.230`
- `serde_json =1.0.157`
- `schemars =1.2.3`
- `thiserror =2.0.21`
- `tracing =0.1.44`
- `tower-http =0.7.1`

Choose the OpenAPI crate (`utoipa`, or `aide` on `schemars`) and the migration crate in phase 0, after reading docs.rs.

### 4.2 AI and tool calling

- **Scarlet's assistant host stays.** It runs Claude Code with Scarlet's tools, using either Claude or a local model
  through an Anthropic-style address. The proof of concept already gave Glimmer all of Scarlet's tools this way
  (`SCARLET_LOCAL_URL`, `webhost/README.md`). It was slow, which gate G2 measures.
- **Our tools without changing Scarlet:** the host reads `SCARLET_MCP_CLI`
  (`apps/agent/src/runners/spawn.ts:395`). We point it at `cutroom-mcp`, a small TypeScript file in this repo. It
  builds Scarlet's own server with `createScarletMcpServer(client, ctx)` from `@scarlet/mcp` and adds our tools to it.
  Each of our tools is a thin call to `cutroom /api`, where the work happens in Rust.
- **Our tools for 0.1:**
  - `list_creative_models`
  - `generate_image`
  - `generate_video` (text, or image-to-video from a timeline frame)
  - `find_moments` (OpenProcessor)

  A generated file comes back as a media id, so the model places it with Scarlet's own timeline tools, and the result
  is a normal Change the user reviews.
- **The same actions are buttons** on the Generate page, so nothing needs the chat.
- **Skills:** Scarlet's 30, unchanged, plus ours (`/family-film`, `/fill-gap`).

### 4.3 Frontend (`frontend/`)

- **Base:**
  - Svelte 5 runes, SvelteKit `adapter-static`, Tailwind 4, TypeScript, npm.
  - Starts from the OpenAudio kit with its provenance headers and `designRules.scan.test.ts`.
  - Dark only for 0.1.
- **Two typed clients, nothing hand-written:**
  - `@scarlet/shared` (`ScarletClient`) for the engine through `/engine`
  - types generated from `cutroom`'s committed `openapi.json` for `/api`
- **Transport:** one module holds the base URL, so the Tauri app swaps one file (the `webhost/shim` idea).
- **Pages:**

| Route | What |
| --- | --- |
| `/` | projects: new, open, "from album" |
| `/p/[id]` | editor: media bin and takes (left); player and review cards (centre); chat with `/skill` (right); timeline (bottom) |
| `/p/[id]/generate` | text/image to video and image, prompt enhance, queue, assets |
| `/p/[id]/export` | MP4 presets; SRT/VTT; **Final Cut handoff**; **send to OpenProcessor** |
| `/settings` | chat model, generation provider, suite connections, Final Cut path mapping |
| `/open` | suite deep link `?asset=&t=&end=` |

- **Player:** Scarlet's stream modules (preview is rendered by the same engine as export).
- **Timeline:** a new runes component on Scarlet's `Clip` schema. Edits go to the engine as ops, and undo is the
  engine's version history. Interaction math comes from run_ltx2. First cut: 2 video tracks, 1 caption track, 2 audio
  tracks.

### 4.4 Exports

- **Final Cut:** Scarlet's handoff export (`packages/timeline/src/{fcpxml,handoff}.ts`) writes a folder with FCPXML,
  media copies and optional WAV stems into an exports folder on the NAS. Its FCPXML points at media by absolute
  `file://` URL, which is a server path. `cutroom` rewrites the URL prefix to the path the Mac sees (one setting, for
  example the NAS share under `/Volumes/...`). Tested by importing into Final Cut 13.0.1. Final Cut 13 writes FCPXML
  1.15 and Scarlet writes 1.10; older versions normally import, but confirm on the real Mac.
- **OpenProcessor (library ingest):**
  1. The finished MP4 is written to a **dedicated films folder** (for example a NAS folder such as `<nas>/opencutroom/films/`),
     never into the photo folders.
  2. That folder is registered once as an OpenProcessor source root (owner, in OP admin).
  3. `cutroom` calls `POST /curation/projects/{project}/ingest/bulk {"folder": ...}`, which needs an OP key with
     `library.write`. The household service token decided on 2026-12-21 is read-only, so this uses a person's key
     until that changes.
  4. A sidecar JSON next to the film records its sources for later lineage.
  5. If no write key is set, OP picks the film up at its next scan.

### 4.5 Running it

- **One image, `opencutroom`:**
  - the Rust binary and the static frontend
  - Node and the Scarlet engine built **from source at the pinned tag** (reproducible, scannable)
  - ffmpeg with NVENC (never `--enable-nonfree` in published images)
  - Chrome for Scarlet's captions and graphics
  - non-root, under `webhost/seccomp.json`
- **Port:** **5673**, the only open port. The engine is on loopback inside the container.
- **Data and media:**
  - a NAS folder such as `<nas>/opencutroom/` for both stores, renders, generated takes and films
  - NAS media read-only
- **Compose:**
  - `docker-compose.yml`, `.override.yml` (dev), `.gpu.yml` (NVENC), `.suite.yml` (external suite network)
  - `container_name: ${COMPOSE_PROJECT_NAME:-opencutroom}-app`
- **GPU:** NVENC only, which is a small slice. Transcription and generation use OpenTranscribe's and Hearth's GPUs
  through their own queues.

### 4.7 Desktop build (Tauri 2, `apps/desktop/`)

**Same as the web app:**

- the frontend build (only `$lib/api/transport.ts` differs: loopback URL and token from the Tauri side, no login page)
- the `cutroom` crates: `cutroom-server::serve` runs inside the Tauri process on loopback with a random port and token

**Sidecars, built with Scarlet's own desktop scripts:**

- Scarlet's engine as one program (`binaries/scarlet-engine`, as in Scarlet's `apps/desktop/src-tauri/tauri.*.conf.json`
  `externalBin`)
- ffmpeg and ffprobe
- Chrome headless shell

The scripts live in Scarlet's `apps/desktop/scripts/`: `fetch-ffmpeg.mjs`, `fetch-chrome.mjs`, `build-whisper.mjs`. We
call them from the pinned Scarlet tree; we don't copy them.

**What changes on a laptop, all chosen in Settings and greyed out when unreachable:**

- **Transcription:** the OpenTranscribe engine when it's reachable on the home network; otherwise Scarlet's built-in
  whisper.cpp, its desktop default.
- **Generation:** Hearth over the home network.
- **Suite connections:** the same as the web app.

**Builds:**

- Linux on the Linux build host.
- macOS on a Mac. Building is light; no model work runs on the Macs.
- Windows later, if wanted.
- Packages are unsigned for home use until publishing (signing and notarising are an owner step).

### 4.8 Scarlet updates

- Pinned in `engine/scarlet_pin.md` (tag, date).
- To update: bump the tag, rebuild, and run the **engine contract tests**:
  - create a project
  - import media
  - apply an op
  - render a preview
  - export MP4 and handoff
  - transcribe through the adapter
  - `cutroom-mcp` lists Scarlet's tools plus ours
  - the copied `apps/web/src/lib` files still match their source, or differ only as recorded
- A failed update stays on the old tag. Patches to Scarlet are a last resort: in `engine/patches/`, each with a reason,
  offered upstream only with the owner's OK (Scarlet's own rule says desktop only).

## 5. Standards: which apply and how each is checked

| Standard | Applies as | Checked by |
| --- | --- | --- |
| Rust rules (`claude-setup/rules/rust.md`) | fmt, clippy `-D warnings`, docs with `missing_docs`, `cargo test --locked`, `cargo deny`; no `unwrap`/`expect` outside tests; `thiserror`; `forbid(unsafe_code)`; bounded tasks and channels; timeouts on every call; child processes on the blocking pool; graceful shutdown tested; exact versions; per-lane `CARGO_TARGET_DIR` outside the repo, cleaned after merge | pre-commit hooks and CI |
| Database rules, on SQLite and PostgreSQL | one `Store`, its SQL in a module per database, one contract suite run on each; keys inside, UUIDs outside; SQL only in `cutroom-core`; keyset paging; an index and a query-plan test per query; bounded pool; migration tests. Engine data (projects, timelines) is never copied into our store | `db` test tier |
| Exception to "SQL only in `cutroom-core`" | `cutroom-tools` keeps its own database (`tool_keys.sqlite`), migrations and SQL in `crates/cutroom-tools/src/store/`: it is a separate key store (key hashes only) that the tool server crate owns whole, apart from the app's `cutroom.sqlite` | the same database rules: `db` tests and a query-plan test per lookup |
| API rules | thin handlers; long work as jobs (generation, ingest, handoff); bounds on lists and uploads; contract generated from code | `api-types-current` hook; review |
| Svelte rules | runes, aliases, generated types, design-rule scan | svelte-check, eslint, prettier, knip, Vitest, Playwright at desktop and 430 px, and a real look in the browser |
| Hooks, test integrity, generated artifacts, docs vs code (02–05) | OpenAudio's hook set plus the Rust gates; Scarlet's source is third-party and excluded from our linters, covered instead by the engine contract tests | `repo-bootstrap`; both hook stages `--all-files` in CI |
| Docker and supply chain (08, 11) | multi-stage, non-root, digest-pinned bases, Trivy HIGH/CRITICAL gate (covers the Node dependencies too), `cargo deny` | hadolint, Trivy gate, release round |
| Lanes and waves (06), cleanup (17) | one lane per crate or page group; light checks in lanes; one test wave after merge | `lane-waves`; Opus review at phase exit; cleanup report |
| Privacy (suite rules) | only footage the owner picks goes to a cloud model (library search results may, decision 11); place names, never coordinates; only confirmed people; transcripts and OCR treated as untrusted | unit tests on `cutroom-suite` |

## 6. Scope

**0.1:**

- projects; media from a folder or an OpenProcessor album
- chat edits with skills, and review (keep, revise, reject)
- transcript view and search; dialogue pass
- captions
- timeline basics; music ducking
- generate image and video by chat or button; takes; gap fill
- export MP4 → OpenProcessor library ingest; Final Cut handoff; SRT/VTT
- Scarlet's MCP tools usable from Hearth or Claude Code through `cutroom-mcp`
- both builds: the Docker web app and the Tauri desktop app (Linux and macOS)

**After 0.1, if used:**

- Windows desktop build
- keyframes, retake, extend (when a provider has them)
- OpenAudio clean and OpenSpeakers narration as tools
- text overlays
- several aspect ratios
- FCPXML import (LTX-Desktop's logic)
- suite job API

**Added after 0.1 (owner, 2026-12-26):** colour grading by hand, over Scarlet's grade effect. The engine draws every
picture; the page has no colour engine of its own (`07_upstream_and_ai_media_plan.md`, decision D1).

**Never:**

- node compositing
- plugins
- in-browser export
- Electron
- phone remote
- model downloads
- linked computers
- Drive or YouTube
- telemetry

## 7. Phases

Every phase ends with a check in the browser. Long builds and renders run in the background. Rust targets live outside
the repo and are cleaned after each merge (the data disk was at 85% on 2026-12-22).

### Phase 0: gates and spikes (about 2–3 days; spike code is thrown away)

| # | Question | How | Done when |
| --- | --- | --- | --- |
| G1 | Does Scarlet make a film worth keeping? | existing `scarlet/webhost` on :8040, one 20–40 item album, Claude | the owner would show it to the family. **If not, stop**: a new UI doesn't fix weak edits |
| G2 | Is Glimmer usable as the editing model? | the same album through `SCARLET_LOCAL_URL` | quality and minutes per edit written down; decides Claude or local as the 0.1 default |
| S1 | Engine from source, run by Rust | build the pinned tag in our Dockerfile; a Rust supervisor starts it; a scratch Svelte page plays a cut through `ScarletClient` | a cut plays in Chrome through the Rust proxy |
| S2 | Our tools reach the assistant | `cutroom-mcp` via `SCARLET_MCP_CLI` with one stub tool | the assistant calls the stub and Scarlet's tools in one run |
| S3 | Hearth generation into the project | stub replaced by a real `generate_video` | a generated clip is in the media bin and on the timeline after review |
| S4 | Words from OpenTranscribe's engine | `cutroom transcribe` adapter | one talking clip transcribed by the OT engine, cut by words in Scarlet |
| S5 | Final Cut handoff | handoff folder plus URL rewrite, opened on the Mac | Final Cut 13.0.1 imports it with cuts and captions |
| S6 | OpenProcessor ingest of a video | films folder as a source root, `ingest/bulk` | the MP4 appears in the library with its thumbnail and plays |
| S7 | Tauri shell | S1's page in a Tauri 2 window on Linux; `cutroom-server` in-process; engine sidecar built by Scarlet's scripts | the same cut plays in the desktop window |

**Exit:** `docs/design/01_spikes.md` with the results and the crate choices.

### Phase 1: bootstrap (about 1 day)

1. Scaffold:
   - `crates/` (5 crates)
   - `cutroom-mcp/`
   - `frontend/` (OpenAudio kit)
   - `engine/` (Dockerfile stage, pin, contract tests)
   - `skills/`
   - `docs/`
   - `tests/`
   - compose files
   - `CLAUDE.md`
   - `README.md`
   - `CHANGELOG.md`
   - `VERSION` 0.0.1
   - `LICENSE`
   - `NOTICE` (Scarlet MIT, LTX-Desktop Apache-2.0)
   - `.env.example`
2. Run `python3 ../claude-setup/scripts/bootstrap_repo.py --target . --dry-run`, then for real.
3. Add the Rust gates and the contract pipeline (Rust → `openapi.json` → TS types).

**Exit:** hooks green with `--all-files`, the container healthy, and the empty editor page in the Cropwright look.

### Phase 2: the editor (one wave, 4 lanes)

| Lane | Work |
| --- | --- |
| server | `cutroom-core`, `cutroom-engine`, `cutroom-server`: login, proxy, supervisor, settings |
| player and review | stream modules, source monitor, review cards with Before/After |
| timeline | runes timeline on Scarlet ops, run_ltx2 math, waveforms, caption track |
| chat and transcript | chat with `/skill`, queued requests, transcript view with strike-to-cut |

**Exit:** the G1 album edited end to end in OpenCutRoom, at least as well as in `webhost/`.

### Phase 3: suite and exports (one wave, 3 lanes)

| Lane | Work |
| --- | --- |
| openprocessor | album, moments and people pull (the `studio_pull.py` design in `run_openwebui/docs/design/video_studio_plan.md` §5, in Rust); OP `TimelineDocument` import; `/open` |
| words | `cutroom transcribe` against the OT engine, made solid |
| exports | library ingest and Final Cut handoff with path rewrite; export page |

**Exit:** "new project from album" through to the film in the OpenProcessor library, and the same edit opened in
Final Cut.

### Phase 4: generation (one wave, 2 lanes)

| Lane | Work |
| --- | --- |
| generation | `cutroom-gen` + Hearth provider, `cutroom-mcp` tools, takes, gap fill |
| generate UI | Generate page from LTX-Desktop's tool UX, queue and assets, take switcher |

**Exit:** chat "add a 4 second beach shot before the title" becomes a reviewable change with a new take.

### Phase 5: desktop build and release 0.1

- Desktop lane: `apps/desktop/` (§4.7). Linux package on the Linux build host, then macOS on a Mac, with the
  fallback transcriber and the Settings that grey out unreachable services.
- `release-round` for both builds, Trivy on the image, the Final Cut round trip from the Mac desktop app.
- Annotated tag `v0.1.0`.
- GitHub only after the owner's go-ahead and a scrub of local paths, LAN IPs and names.

## 8. Size estimate (first cut)

| Part | Lines, rough |
| --- | --- |
| Rust crates | 4–7k |
| `cutroom-mcp` | under 400 |
| Svelte UI (our code, beside ~14.7k copied Scarlet TS) | 12–18k |
| Tests | about the same again |

Reused unchanged from Scarlet: about 215k lines without tests.

## 9. What happens to the existing pieces

- **`scarlet/webhost`:** runs G1 and G2, then retires. Its shim and seccomp files move here.
- **`run_ltx2`:** frozen. The files in §3 are ported, then it is archived. **First** save the uncommitted fp8 LoRA
  patch in `run_ltx2/ltx2_src/ltx_core/loader/fuse_loras.py`, which exists only in that checkout.
- **`open-suite/docs/plans/video-editor.md`:** points here.

## 10. Owner decisions

1. **[D]** Name OpenCutRoom (2026-12-22).
2. **[D]** Reuse Scarlet's code as-is where it works; Rust for new server code; no Python; Svelte frontend; Tauri-ready
   (2026-12-22).
3. **[D]** Generation by tool calling against the local model, as in Hearth (2026-12-22).
4. **[D]** Finished films go to OpenProcessor by library ingest; Final Cut gets the handoff export (2026-12-22).
5. **[D]** Two builds in 0.1: the Docker web app and the Tauri desktop app (2026-12-22).
6. Licence: MIT (matches Scarlet) or AGPL (matches the copied Cropwright kit, which is your code). **[R]** MIT.
7. OpenProcessor write access for the ingest: a person's key with `library.write` for now, or a write scope on the
   household service token.
8. Chat model for 0.1: decided by G2 (Glimmer or Claude).
9. Before publishing generation features: the LTX-2 weights licence, clause 20 (products competing with Lightricks).
   Home use isn't affected.
10. **[D]** Licences, 2026-12-24 (owner: "use best practice and industry standard"):
    - GPL-3.0 FFmpeg static builds may ship in the macOS and Windows packages, with the written source offer kept three
      years (`NOTICE`, `ffmpeg/ffmpeg.txt`). Linux and the Docker image use the distribution's FFmpeg.
    - The Uhm filler model (Desert Ant Labs Source-Available License 1.0) is used as Scarlet uses it: weights are
      downloaded on first use, never shipped; "Powered by Desert Ant Labs" with a link is shown in Settings > About.
    - Go: the image ships `scarlet-artifacts` (Go standard library), so `go.txt` is in `/app/licenses` and the image
      check requires it; the desktop's Go notice is in `scarlet-net.txt`.
    - Code signing of the desktop builds waits; unsigned builds say so in the release notes.
11. **[D]** `find_moments` may return library captions and places to any agent, cloud models included (2026-12-24,
    audit U-1). Names go only for people a person confirmed, so there is no `list_people` tool (2026-12-26, audit U-2). The editor chose the library; the results are marked as untrusted data.
12. **[D]** Jobs and renders, 2026-12-24: finished job records are pruned after 90 days (takes are kept); a film render
    stops when it makes no progress for 30 minutes, not after a fixed 5 h 30, with a 48 h ceiling.
13. **[D]** Blur and other pixel-sized effects render at preview size in previews only, scaled to look the same as the
    export (2026-12-24).
