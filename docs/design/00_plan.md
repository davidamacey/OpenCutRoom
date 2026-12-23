# OpenVideoEditor: plan

Draft 2026-12-22. Nothing is built yet: this repo holds only this plan. Research notes behind it (local, not committed)
are in `.claude/work/research/{scarlet,ltx,suite,market}.md`. Every fact there carries a path or a source URL. The
owner's call on the one big choice below comes before any code.

Paths outside this repo are absolute on superserver. Before the repo goes public, scrub them, as `run_ltx2` did in
`4dd3ff9`.

## 1. What we are building, in one paragraph

A self-hosted, browser-based, AI-first video editor in **Svelte 5 + TypeScript**, styled like Cropwright and the other
Open* apps. You bring footage, or pull an album from OpenProcessor. Then you ask for an edit in chat or with a skill
(`/dialogue-pass`) and review each AI change against the original (keep, revise, reject). You can fill gaps with
generated video or images, and export an MP4, captions, or a timeline for Final Cut. It is **not** Final Cut or
Resolve: finishing still happens there. It plugs into OpenSuite. It reads OpenProcessor, OpenTranscribe, OpenAudio
and OpenSpeakers, generates through Hearth, and sends the finished film back.

## 2. The three sources, and what each gives us

| | Scarlet (`/mnt/nvm/repos/scarlet`) | LTX-Desktop latest (v1.3.4, 2026-12-21) | `run_ltx2` / OpenLTXUI (owner's Svelte port, March 2026) |
|---|---|---|---|
| What it is | MIT AI cut editor: chat edits with review, transcript, dialogue pass, captions, sound, PiP, export | Apache-2.0 generation app: LTX 2.5 text/image/audio-to-video, keyframes, retake, extend, IC-LoRA, LoRA, image gen, queue, assets; its timeline editor is now "legacy" | SvelteKit + FastAPI + Celery port of the March LTX-Desktop editor and generators |
| Stack | Node engine (Hono, node:sqlite, ffmpeg/NVENC, whisper.cpp, ONNX), MCP tools, React 19 UI, Tauri shell | Electron + React, Python FastAPI with in-process PyTorch | Svelte 4-style components, FastAPI, Postgres, Celery, in-process LTX 2.3 |
| Maturity | ~125 commits a day, 485 tags in 6 weeks, ~13k tests, CI on 3 OSes | Beta, internal sync drops, large test suite | 10 commits in 5 days, known defects (undo off by one, export drops audio/gaps/effects, retake has no UI, cancel does not stop a job) |
| Worth taking | **The engine** (timeline versions, change review, render, transcription, ~120 MCP tools, 30 skills) and the plain-TS packages `@scarlet/timeline`, `@scarlet/shared` | **Feature set and UX** of the generation tools; the provider-lane queue design (`docs/generation-queue-lanes.md`); `timeline-import.ts` (FCPXML import); LoRA/IC-LoRA recipe JSON | Timeline interaction math (`snap.ts`, `overlap.ts`, `linked.ts`, `srt.ts`), the `<video>` pool idea for the program monitor, tool behaviours (ripple, roll, slip, slide), generation forms as markup reference |
| Not worth taking | 107k lines of React UI, Tauri, linked computers, Drive, YouTube, telemetry | Electron shell, in-process torch, model download manager, phone remote | Undo, export task, Svelte 4 stores, untyped timeline API, UUID primary keys, SQL in handlers |

Detail: Scarlet in `research/scarlet.md` §1–9, LTX in `research/ltx.md` A–D, market in `research/market.md`.

## 3. Market check (2026-12-22)

- **Nobody ships a Svelte, self-hosted, web AI editor with server GPU rendering.** Absence is unconfirmed, but none
  turned up. The closest products are all React:
  - **OpenChatCut**: AGPL, Remotion, already the fallback in `open-suite/docs/plans/openchatcut.md`.
  - **OpenReel**: MIT, WebCodecs.
  - **Scarlet**: MIT, desktop.
- **Don't build on:**
  - Remotion (paid licence for companies)
  - Twick (not OSS)
  - the openvideodev engine (restricted)
  - ffmpeg.wasm (0.04–0.08x native)
  - Etro (GPL, unfinished)
  - MLT (a second timeline model we don't need)
- **Do use:**
  - ffmpeg + NVENC on the server
  - faster-whisper / whisper.cpp word times
  - wavesurfer.js (waveforms)
  - mediabunny (only if browser-side thumbnails are needed)
  - OTIO in Python only for EDL/AAF, if ever asked for
  - FCPXML 1.10–1.13 writers (Scarlet's), tested against a real Final Cut 13 import
- **Name:** "OpenVideo Editor" (openvideodev) and two small `OpenVideoEditor` repos already exist. This is an owner
  decision before going public (§12).

## 4. The one big choice: whose engine?

Three ways to "combine all three":

| Option | What it means | Cost | Verdict |
|---|---|---|---|
| **A. Svelte UI over Scarlet's engine** | Run Scarlet's headless engine and agent host as a pinned sidecar. The Svelte app talks to it through `@scarlet/shared`'s typed `ScarletClient`. Our own small FastAPI service adds what Scarlet lacks: suite connectors, generation, the suite job API | Svelte UI (~12–18k lines for the first cut) + a small Python service + a thin patch set on the engine | **[R] Recommended** |
| B. Our own engine; take only `@scarlet/timeline` | Python FastAPI + Celery engine of our own: ffmpeg render compiler, transcription, agent tool loop, MCP; the timeline schema vendored from Scarlet | Rebuilds ~150k lines Scarlet already has (render 44k, mcp 36k, server 90k), with fewer tests | Fallback if A fails its gate |
| C. Keep Scarlet's React UI (today's `webhost/`) and add generation | Smallest code | Not Svelte, not our look, upstream is desktop-only by policy | Already running as the proof of concept; not the goal |

Why A:

1. The standards say never hand-roll what exists. Scarlet's engine is MIT, framework-free, tested, and its packages
   import no React (`research/scarlet.md` §6).
2. The UI is what the owner wants different (Svelte, Cropwright look, LTX generation, suite links). That's the part we
   write.
3. It keeps the existing suite decision intact (`open-suite/docs/decisions.md`, 2026-12-22): "use Scarlet whole first,
   connect at the edges, reuse the parts we like". Only the UI changes.

Risks of A, each with a phase-0 spike (§7):

- **Upstream churn.** About 125 commits a day. Pin a release tag and keep our patches small and few (§5.3).
- **Two stores.** The engine keeps projects in its own SQLite; our service keeps jobs and suite links in Postgres. The
  boundary is strict: the engine owns timelines and media, and we own nothing that duplicates them.
- **The agent loop runs in an external harness** (Claude Code, OpenCode). A local model must speak the Anthropic API
  (vLLM does). Glimmer was too slow on 2026-12-22. This is a model choice, not an architecture problem.
- **Node in a Python-and-Rust house.** The engine is a black-box container we build from a tag, not code we maintain.

## 5. Architecture

```text
 browser ── SvelteKit app (static, nginx :5673) ─────────────────────────────────────────┐
              │  /engine/*  (nginx adds the engine token; the browser never sees it)     │
              │  /api/*     our service                                                  │
              ▼                                                                          ▼
   ┌───────────────────────────┐   HTTP + WS        ┌──────────────────────────────────────────┐
   │ engine (Scarlet, pinned)  │ ◄───────────────── │ studio API (FastAPI :5674)               │
   │ projects, versions, ops,  │  import media,     │ auth, suite connectors, generation jobs, │
   │ change review, render,    │  read timeline     │ /v1 job API, /open deep link, MCP server │
   │ transcription, cut stream │                    │ Postgres (:5676), Redis (:5677)          │
   │ agent host → claude/      │ ── MCP (ours) ───► │ Celery worker: queues cpu, gen           │
   │ opencode + scarlet-mcp    │                    └───────┬──────────────────────────────────┘
   └───────────┬───────────────┘                            │ server-side, keys never in browser
               │ GPU: NVENC render, whisper                 ▼
               ▼                       OpenProcessor  OpenTranscribe  OpenAudio  OpenSpeakers  Hearth
            ffmpeg / whisper.cpp       (album,        (words,         (clean     (narration)   (t2v, i2v,
                                        moments)       speakers)       sound)                   images)
```

### 5.1 Frontend (`frontend/`)

- Svelte 5 runes, SvelteKit with `adapter-static`, Tailwind 4, TypeScript, npm. It starts from the **OpenAudio kit**,
  the most recent copy of the Cropwright look (`research/suite.md` §1, "Files to copy"). Keep the provenance headers
  and the `designRules.scan.test.ts` guard.
- Two API clients:
  - `@scarlet/shared`'s `ScarletClient` for the engine. Its types are the contract (one source, no hand-written copy).
  - `@hey-api/openapi-ts` types generated from our `backend/openapi.json` (house rule; a hook fails when stale).
- Pages:

| Route | What |
|---|---|
| `/` | projects: new, open, "from album" |
| `/p/[id]` | the editor: media bin left; player and review cards centre; chat right; timeline below |
| `/p/[id]/generate` | generation tools (text/image to video, image, later keyframes, retake, extend), the queue and the assets panel; results land in the media bin |
| `/p/[id]/export` | MP4 presets, SRT/VTT, Final Cut handoff (FCPXML), OTIO, back to OpenProcessor |
| `/settings` | models (agent and helpers), suite connections, generation provider |
| `/open` | the suite deep link (`?asset=&t=&end=`) |

- **Player:** port Scarlet's plain-TS cut streaming (`apps/web/src/lib/{cutStream,fastFileStream,previewBuffer}.ts`,
  MIT, keep the notice). That gives server-rendered fragmented MP4 through MediaSource, so preview equals export and
  there's no client compositor to build. Use run_ltx2's `<video>` pool only for the source monitor.
- **Timeline:** a new Svelte 5 component on **Scarlet's `Clip` schema**. Edits are sent to the engine as `ops` (never
  as whole-timeline writes), and undo goes through the engine's versions. Interaction math (snap, overlap, linked
  clips, SRT) is ported from `run_ltx2/frontend/src/lib/timeline/*.ts` with tests. Waveforms come from the engine
  (100 points per second) drawn with wavesurfer.js or canvas. First cut: 2 video tracks, 1 caption track, 2 audio
  tracks, with trim, split, move, ripple delete, and fades.
- **Review:** Scarlet's change model (proposed, ready, approved, rejected, revising) as cards with Before/After, Keep,
  Revise and Reject. This is the core of "AI-first".

### 5.2 Studio API (`backend/`)

FastAPI, Celery, Postgres 18, Redis: the suite norm. It follows `rules/api.md` and `rules/database.md`: thin handlers,
services, SQL only in repositories, bigint keys inside and UUIDs outside, keyset paging, timeouts on every outbound
call.

| Module | Does |
|---|---|
| `connectors/openprocessor` | List libraries, albums, events, memories. Pull an album into an engine project: originals by Range, context notes (time, place **name**, confirmed people, caption, best moments from `L/videos/{id}/moments`). Read-only, OP API key server side, scopes `library.read` + `curation.read`. This is `studio_pull.py` (`run_openwebui/docs/design/video_studio_plan.md` §5) as a service. Also import OP's `TimelineDocument` v1 (memories film) as a starting cut |
| `connectors/opentranscribe` | Words with times (`/api/files/{uuid}/segments?include=words`) handed to the engine through its external-transcriber adapter, so nothing is transcribed twice |
| `connectors/openaudio` | `POST /api/v1/recordings/{id}/clean`; the result is added as a sound track |
| `connectors/openspeakers` | `POST /v1/audio/speech` narration; the result goes to the media bin |
| `generation/` | A `GenerationProvider` protocol with declared capabilities (`t2v, i2v, image, keyframes, retake, extend, a2v, v2v`), copying LTX-Desktop's lane design. First provider: **Hearth** `/v1/videos` (t2v, i2v) plus Hearth images. Later: the LTX cloud API or a dedicated LTX worker for retake, extend and IC-LoRA. Tools a provider can't do are greyed out in the UI, never faked. Results are copied into our store at once (Hearth deletes after 1 h) and imported into the engine project as normal media |
| `jobs/` | The suite job API v1 (`open-suite/contracts/job-v1.yaml`, planned): `GET /v1/operations`, `POST /v1/jobs` (`film_from_album`, `render`, `export_fcpxml`), status, cancel, outputs |
| `mcp/` | Our MCP server (Streamable HTTP) with `generate_clip`, `generate_image`, `find_moments`, `narrate`, `clean_sound`. The engine's agent gets it next to `scarlet-mcp`, so chat can ask for b-roll or a title card |
| `auth/` | Household login (cookie), the per-app service token for the suite (`open-suite/docs/plans/service-access.md`), and a `whoami` route |

No torch and no model weights in this service: GPU work happens in the engine (render, whisper) or in other apps.

### 5.3 Engine (`engine/`)

- Build from a **pinned Scarlet release tag**: `engine/Dockerfile` builds `apps/server` + `apps/agent` + `packages/*`
  from source (not the `.deb`, so the image is reproducible and Trivy-scannable). It runs the engine headless, the
  agent host, ffmpeg with NVENC, whisper.cpp and headless Chrome. It is non-root, under the seccomp profile from
  `scarlet/webhost/seccomp.json`.
- Patches live in `engine/patches/*.patch`, applied at build. Each one is small, carries a reason, and is offered
  upstream only with the owner's OK, since Scarlet says desktop only. Expected:
  1. `OPENAI_BASE_URL` passed to the OpenAI transcriber (`apps/server/src/transcribe/index.ts:139`). It is otherwise
     unused, and is needed only if the adapter route fails.
  2. Extra MCP servers for the agent host (if the spike shows it can't be done by config).
  3. Whatever `webhost/shim/*` shows the engine needs outside Tauri. Most of it lives in the frontend, not as a patch.
- Upgrades: bump the tag, run the engine contract tests (§8), and merge. A failed upgrade stays on the old tag.

### 5.4 Ports and compose

- Ports, all free on 2026-12-22: **5673** web, **5674** API, **5675** Flower, **5676** Postgres, **5677** Redis. The
  engine runs on the internal network only (no host port).
- Files: `docker-compose.yml` (base), `.override.yml` (dev, hot reload), `.gpu.yml` (engine GPU), `.prod.yml` (Hub
  images), `.suite.yml` (external `suite_net`), chosen by `COMPOSE_FILE`. Follow OpenAudio's pattern:
  - `name:`
  - `container_name: ${COMPOSE_PROJECT_NAME:-openvideoeditor}-<svc>`
  - `x-env` with only the variables each service reads
  - healthchecks with `service_healthy`
  - only web and API bound to the LAN
  - NAS media mounted **read-only**
- GPU: the engine gets one GPU through `device_ids`, and renders one at a time. It takes a `gpu-lease`
  (`open-suite/tools/gpu-lease/`) around renders and transcription where the engine allows it; otherwise the API
  holds the lease while it drives a render. Which GPU is an owner call (§12), because `host-coord` and `gpu-lease`
  disagree today.

## 6. Scope: in, later, never

**Version 0.1 (useful, not overkill):**

- Projects, media bin, import from a folder (NAS, read-only) or an OpenProcessor album
- Chat edits with Scarlet's skills, and change review (keep, revise, reject)
- Transcript view with strike-to-cut and search; dialogue pass (retakes, fillers, dead air)
- Captions (style, word highlight), burn-in or SRT/VTT
- Timeline with the basic edits listed in §5.1; music under speech (engine ducking)
- Generate a clip or image through Hearth into the media bin, then onto the timeline by hand or by chat
- Export MP4 (NVENC) and a Final Cut handoff (FCPXML, tested in Final Cut 13); finished film back to OpenProcessor
  (owner check: OP has no upload route in its contract today, so this may need a watched folder)

**Later, if 0.1 is used:**

- Retake, extend, keyframes and IC-LoRA (need a provider that has them)
- OpenAudio clean, OpenSpeakers narration
- Multicam and screen sync
- Suite job API and MCP for Hearth chat ("make a film of the summer trip")
- Mixes (several aspect ratios)
- OTIO/EDL via Python adapters

**Never:**

- colour grading
- node compositing
- a plugin system
- in-browser export (ffmpeg.wasm)
- Electron or Tauri shells
- mobile
- phone remote
- model download manager
- linked computers, Google Drive, YouTube upload
- telemetry

## 7. Phases

Each phase ends with a check in the browser, not only green tests (house rule). Long jobs run in the background; GPU
work is booked with the other apps over relay.

### Phase 0: gates and spikes (no app code; about 2–3 days)

| # | Question | How | Done when |
|---|---|---|---|
| G1 | Can Scarlet make a film worth keeping? (the open gate from `open-suite/docs/plans/video-editor.md` phase 1) | Existing `webhost/` on :8040, one 20–40 item album, Claude (Haiku first) | The owner would show it to the family. **If not, stop.** Building a nicer UI doesn't repair weak edits; go to option B or OpenChatCut |
| S1 | Engine headless from a pinned tag, in our own container | `engine/Dockerfile` from source; a scratch Svelte page lists projects and plays one cut stream through `ScarletClient` | A cut plays in Chrome from the Svelte page |
| S2 | Can the agent use a second MCP server? | Add a stub `generate_clip` MCP server; ask the agent for b-roll | The agent calls the stub and imports its file |
| S3 | Hearth generation into a project | `POST /v1/videos` then import to the engine | A generated clip is on the timeline |
| S4 | Words from OpenTranscribe through the adapter | The adapter executable reads `segments?include=words` | One talking clip is cut by words without whisper running |
| S5 | Final Cut round trip | Scarlet's FCPXML from S1 into Final Cut 13.0.1 on the Mac | Imports with cuts and captions intact |

**Exit:** the owner records the engine decision (A or B) in `open-suite/docs/decisions.md`, and the spike notes go to
`docs/design/01_spikes.md`. Spike code is thrown away.

### Phase 1: repo bootstrap (about 1 day)

1. Scaffold:
   - `frontend/`: the OpenAudio kit copied per `research/suite.md` §1
   - `backend/app/{api,services,repositories,schemas,db,core,workers}`
   - `engine/`
   - `docs/`
   - `tests/`
   - compose files
   - `CLAUDE.md`
   - `README.md`
   - `CHANGELOG.md`
   - `VERSION` 0.0.1
   - `LICENSE` (owner, §12)
   - `.env.example`
2. `python3 /mnt/nvm/repos/claude-setup/scripts/bootstrap_repo.py --target . --dry-run`, then for real. This sets up
   the pre-commit hooks (as OpenAudio), guards with baselines, CI, the Trivy gate, Alembic migration tests and
   markdownlint.
3. Contract pipeline: FastAPI → `backend/openapi.json` → `npm run gen:api`, with the `api-types-current` hook.
4. Docusaurus `docs-site/` only once there are users. Until then, `docs/` is enough.

**Exit:** `pre-commit run --all-files` is green, the compose stack is healthy, and an empty editor page renders in the
Cropwright look at desktop width and at 430 px.

### Phase 2: the editor (the bulk; one lane-wave of 4 lanes)

| Lane | Work |
|---|---|
| shell | projects page, settings, auth, nginx engine proxy with the token injected |
| player | cut-stream port, source monitor, review cards with Before/After |
| timeline | Svelte timeline on Scarlet ops, ported snap/overlap/linked math, waveforms, captions track |
| chat | chat panel, `/skill` picker, queued requests, transcript view with strike-to-cut |

**Exit:** the G1 album edited end to end in OpenVideoEditor, as well as or better than in `webhost/`.

### Phase 3: suite in (one wave, 2 lanes)

| Lane | Work |
|---|---|
| openprocessor | album, moments and people pull; `TimelineDocument` import; `/open` deep link |
| words | OpenTranscribe words via the adapter (S4 made real) |

**Exit:** "New project from album" makes a context-rich rough cut that's better than one made without the context
(the open-suite phase 2 test).

### Phase 4: generation (one wave, 2 lanes)

| Lane | Work |
|---|---|
| provider | `GenerationProvider` protocol + Hearth provider, `gen` Celery queue, result copy-in, MCP `generate_clip`/`generate_image` |
| generate UI | generate page (text to video, image to video, image) ported from LTX-Desktop's tool UX with Svelte 5 markup; queue and assets panel; "fill this gap" on the timeline (neighbour frames as the image-to-video start) |

**Exit:** chat "add a 4 second establishing shot of a beach before the title" produces a reviewable change.

### Phase 5: release 0.1

- Run `release-round` (G0 → R → C1 → C6).
- Trivy, the FCPXML round-trip check in Final Cut, and the finished film back to OpenProcessor.
- Annotated tag `v0.1.0`.
- Push to GitHub only after the owner's go-ahead and a scrub of local paths, LAN IPs and names.

### After 0.1

Choose from "Later" in §6 by what was actually used. Archive `run_ltx2` once its useful files are ported. **First** save
the uncommitted fp8 LoRA patch in `run_ltx2/ltx2_src` (`ltx_core/loader/fuse_loras.py`), which exists only in that
checkout.

## 8. Standards: which apply and how each is checked

| Standard | Applies as | Checked by |
|---|---|---|
| Hooks and ratchets (02) | Full OpenAudio hook set: ruff, mypy, bandit, tsc, eslint, prettier, svelte-check, knip, gitleaks, shellcheck, hadolint, markdownlint, conventional commits; never `--no-verify` | pre-commit on commit and push; CI runs both stages with `--all-files` |
| API rules | thin handlers, long work on Celery, timeouts on every connector call (httpx with explicit limits), response models | review question; a guard test that lists outbound clients without a timeout |
| Database rules | bigint keys, public UUIDs, repositories only, keyset paging, an index and EXPLAIN test per query, bounded pool | tests in the `db` tier; migration tests (09) |
| Generated artifacts (04) | `openapi.json` and the frontend types; the engine contract is `@scarlet/shared` at the pinned tag | `api-types-current` hook; engine contract tests (create project, add media, op, render, export) run on every tag bump |
| Test integrity (03) | tiers `unit`, `db`, `e2e`, `gpu`; parity ledger, assertion and skip guards | guards in hooks; tier matrix `tiers.toml` |
| Svelte rules | runes only, `$lib`/`#lib` aliases, generated types, design-rule scan | svelte-check, the `designRules.scan.test.ts` guard, Playwright at desktop and 430 px, plus a real browser look before "done" |
| Docker and supply chain (08, 11) | multi-stage, slim, non-root, digest-pinned bases, no `--enable-nonfree` ffmpeg in published images | hadolint, the Trivy gate, the release round |
| Docs vs code (05) | README and docs name only real routes and env vars | the `docs-vs-code` hook |
| Lanes and waves (06) | worktrees in `.claude/worktrees/`, light checks in lanes, one test wave after merge | `lane-waves` skill; an Opus reviewer at each phase exit |
| Files and cleanup (17) | scratch in `.claude/tmp/`, notes in `.claude/work/` | end-of-task cleanup report |
| Privacy (suite rules) | only footage the owner picks goes to a cloud model; place names, never coordinates; only confirmed people; OCR and transcripts treated as untrusted input | connector unit tests assert that no coordinates or unconfirmed names leave the service |

## 9. Reuse ledger (what we copy, from where, under which licence)

| From | What | Licence | How |
|---|---|---|---|
| Scarlet | engine (`apps/server`, `apps/agent`, `packages/*`) | MIT | built from a pinned tag in `engine/`; not vendored into our source |
| Scarlet | `@scarlet/timeline`, `@scarlet/shared` (with its zod patch) | MIT | workspace dependency from the same tag (not on npm) |
| Scarlet | `apps/web/src/lib/{cutStream,fastFileStream,previewBuffer}.ts` | MIT | copied with the notice, then tested |
| Scarlet | `skills/*/SKILL.md` | MIT | ship as-is in the engine; our own skills (`/family-film`) added beside them |
| LTX-Desktop | generation tool UX, queue-lane design, `shared/{lora,ic-lora}-recipes.json`, `frontend/lib/timeline-import.ts` (later) | Apache-2.0 | re-implemented in Svelte; copied files keep the notice; a `NOTICE` file |
| run_ltx2 | `lib/timeline/{snap,overlap,linked,srt}.ts`, editor tool behaviours | owner | ported to runes with tests |
| OpenAudio / Cropwright | UI kit, shell, tokens, design guard | owner (AGPL-3.0 in those repos) | copied with provenance headers |
| LTX-2 weights | used only through Hearth or a provider | LTX-2 Community License (clause 20: products competing with Lightricks need a commercial licence) | not bundled; note this in the README before publishing generation features |

## 10. Size estimate (first cut, to keep it honest)

| Part | Lines (rough) |
|---|---|
| Svelte UI (editor, generate, export, settings) | 12–18k |
| Studio API, connectors, generation, MCP | 4–6k Python |
| Engine container and patches | < 500 |
| Tests | about the same as the code |

This compares with Scarlet's ~215k lines without tests: the point of option A.

## 11. What happens to the existing pieces

- **`scarlet/webhost/`**: stays running for G1, then becomes the reference for `engine/` and the nginx token
  injection. No more features (owner decision 2026-12-22).
- **`run_ltx2`**: frozen; the files in §9 are ported, then archived. Hearth already serves LTX generation.
- **`open-suite/docs/plans/video-editor.md`**: gets a pointer to this plan. Its phases 1–4 map to phases 0, 3, 3 and
  later here. **`openchatcut.md`** stays the fallback.

## 12. Owner decisions needed

1. **Engine: option A (Scarlet engine under our Svelte UI)?** **[R]** yes, subject to G1 and S1–S3.
2. **Repo licence:** MIT (matches Scarlet, easiest to share) or AGPL-3.0 (matches the copied Cropwright kit, which is
   your code, so either works). **[R]** MIT, relicensing the copied kit files.
3. **Name:** keep "OpenVideoEditor" despite the existing "OpenVideo Editor", or pick another.
4. **GPU for the engine:** GPU 1 (3080 Ti, enough for NVENC and whisper large-v3-turbo) or a share of 0/2. Settle the
   `host-coord` vs `gpu-lease` disagreement first.
5. **Agent model:** Claude for family films (only picked footage leaves the house), with a local model through the
   Anthropic-style API as the private option.
6. **Light theme:** the Cropwright kit is dark-only and `rules/svelte.md` asks for both. **[R]** dark only for 0.1.
7. **Finished film back to OpenProcessor:** add an upload/import route there, or use a watched folder.
