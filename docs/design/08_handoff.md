# Handoff: what is left after 0.2.1

State on 2026-12-27, written so a fresh session can pick up any item alone. Read the root `CLAUDE.md`, then this page.
Lane cards are in [`07_upstream_and_ai_media_plan.md`](07_upstream_and_ai_media_plan.md) and
[`09_medium_items_plan.md`](09_medium_items_plan.md); older open items are still in
[`06_next_steps.md`](06_next_steps.md).

## Done

- **New in 0.2.1:** every model's licence shown in the app and docs (owner,
  2026-12-27: all models stay available, each licence documented), and OpenSpeakers joined by setup. Narration is on
  in the owner's running app.
- Waves 0 to 4 of plan 07 and every small and medium item of plan 09: music and sound effects (generate, and search
  free libraries), fit music to the cut, level meters and loudness, two-up trim view, keyframe curves, changeable
  shortcuts, FCPXML import, smooth slow motion, the Styles page, a longer limit for a long film's last join.
- Engine: Scarlet v0.1.1666 with patches `0001` to `0022` (`opencutroom/fixes-v0.1.1666` in the Scarlet checkout).
- A new engine migrates the library's database. Back up before updating an install: `./opencutroom.sh backup`.

**Audio engine:** in release 0.3.0; its plan is [`10_audio_engine_plan.md`](10_audio_engine_plan.md).

State on 2026-12-28: proven against the release candidate (build 0.8.0, contract 1.25), with fixes to the emotion
reading, the summary line and `engine-models` not yet in a release. Not seen from a real engine: a refusal. Waiting on
OpenTranscribe: the released image and the shared-engine client.

## 1. Known limits

Nothing below blocks normal use. Anything taken up starts with a test seen to fail.

### 1.1 Pictures with a blur box (optional, owner undecided)

- **What:** `cutroom` leaves a picture with a blur box out of its own contact sheets
  (`crates/cutroom-suite/src/op/pictures.rs`, `crates/cutroom-suite/src/overview.rs`). The engine's own frame tools
  know nothing of the boxes, so the assistant can see a pulled original through them.
- **Owner, 2026-12-27:** not to be done now, and possibly not at all: blurred pictures could change what the assistant
  understands of a shot, and so the edit.
- **If taken up:** keep the boxes beside the media and apply them in an engine patch to model-facing pictures only
  (`routes/renders.ts` frame, `routes/inspection.ts`, `packages/mcp/src/inspection-tools.ts`). Blurring at pull time
  would also blur the finished film.
- **Meanwhile:** the privacy promise holds for `cutroom`'s own tools only. `docs-site/docs/integrations/suite.md`
  says so.

### 1.2 By design

- A run of the "Make a video" box resumes only in the same browser. Saved grade stills are kept in the browser.
- A change you ask the assistant for is made at once; **Reject** takes it back. Only its suggestions wait for approval.
- A further cut next to a kept one is listed in the same **Review** card, which still reads **Kept**: the engine groups
  neighbouring cuts.

### 1.3 Edges of the newer features

| Feature | Edge |
| --- | --- |
| Styles | picking one writes a pointer the assistant must open with `style_guide_get` (untried with a real model); no draft editing, skill management or style delete |
| Meters | off at first on touch screens; the desktop app routes sound through Web Audio (try Safari) |
| Trim view | only while dragging with Ripple, Roll, Slip or Slide |
| Adjustment clips | engine patches 0020 and 0023 (transform, mask and blend: [plan](17_adjustment_extras_plan.md)). No chroma key, steadying, tracked window or AI mask, on purpose; a track's own effects do not reach it. A transform enlarges the finished picture, so footage larger than the video is softer than with the clip's own size. The GPU preview helper draws a plain punch-in (size and place, unturned, that keep the frame covered) and refuses a stretch with anything else, so FFmpeg draws that. Sharpen, grain and noise reduction look stronger in the small preview |
| Compound clips | engine patches 0021 and 0022. Driven in a browser by `frontend/e2e/compound.spec.ts` (exports, preview playback, open, undo, take apart) on 8 s of 360p footage, and by hand on 90 s of 800p film. Three deep; no captions inside. Changed as a whole (graded, masked, retimed, faded), its part is drawn again for every section that shows it, so long ones preview slower; in HDR it is drawn in standard range. AI masks, takes, smooth slow motion, sound clean-up and replace are not offered on one, nor on clips inside while it is open. Other editors get the clips inside |
| Keyframe curves | no curve choice for speed or sound keys; the Resolve preset keeps Q, W and Y |
| FCPXML import | never read a file written by Final Cut itself; titles, effects and colour are listed as left out |
| Fit music | one join per song; refused when the bars are unclear or the song is retimed. Unclear bars are common: the engine wants a low-end accent on one beat of each group, and 6 of 8 real CC0 songs tried on 2026-12-28 were refused |
| Smooth slow motion | copies are 8-bit (HDR tags kept); Log and see-through video are refused; about 1.4 frames a second at 720p on a busy host, so a minute of HD can take an hour |
| Sound generation | no key, lyrics or seed fields on the page; "Waits in Review" is forgotten on a reload, so **Add** can be pressed twice |
| Free sound search | the credit line is shown and kept with the file (see the file's details) but not put on the closing card; Freesound files are its MP3 previews; adding twice imports twice |
| Phone width | every page fits 390 px, but the timeline toolbar wraps to six rows, so the timeline starts below the first screen |
| Free sound search | searches leave the house from OpenSoundRoom, which ignores proxy variables (`trust_env=False`); change that in its repo if searches must use a proxy |

## 2. Tried against the real thing

On 2026-12-27, against the running web app (`frontend/e2e/live-*.spec.ts`, run with `E2E_ASSISTANT=1`,
`E2E_HEARTH=1`, `E2E_LIBRARY=1`, `BASE_URL` and `E2E_PASSWORD`):

- **The assistant** (a cloud model, by API key): a requested cut, then **Keep**, and a cut, then **Reject**.
- **Hearth**: a picture generated into a new project.
- **OpenProcessor**: its library found, a moment search, a memory's photos copied into a project.

It needs both keys to carry `curation.read`, and OpenProcessor's image engine running. Its built-in library (`core`)
is never in its project list, so `cutroom` asks for it by name.

Also tried: **OpenSpeakers** narration in a built-in voice (`live-narration.spec.ts`, `E2E_SPEAKERS=1`), free sound
search and a local sound effect through **Hearth** (`live-hearth.spec.ts`), and the **OpenTranscribe audio engine**
(build 0.8.0, contract 1.25, on 2026-12-28): words with times, two speakers, loudness, clean-up, laughter, separation
and a transcript through it (`live-engine`, `live-separation` and `live-transcript.spec.ts`), with the proof of each in
[`10_audio_engine_plan.md`](10_audio_engine_plan.md) §2.

On 2026-12-28, by hand in a browser at 1440x900 and at 390x844, on a new install on PostgreSQL, with real footage (scenes
of Blender's *Tears of Steel*, 1920x800, CC BY 3.0) and CC0 music, without an assistant key:

- Importing several files (upload and server folder), transcription, cutting words in the transcript, captions from SRT,
  titles, the four scopes, level meters and loudness.
- Trim view with all four tools; two camera angles, switched by key and click; fit music; smooth slow motion; speed and
  keyframes; an adjustment clip over 100 s; a compound clip, opened and left.
- Preview playback with sound across cuts; the film export; SRT and VTT; EDL, OTIO, FCPXML and Premiere XML (well
  formed, media paths right), and the FCPXML and OTIO files imported back.
- The make box and Review without a key: both say that no assistant is set up.
- Everything was still there after the stack was taken down and started again.

Found and fixed: playing right after moving the playhead played the old place; a jump while paused left the timeline
behind; scrolling a tall timeline moved the lanes without their headers.

Not tried, for want of them: camera sync by sound (it is the assistant's work), two cameras of a real event (the second
angle was made from the first), the editors the handoff files are for, and a phone or tablet itself.

Still to try. Each needs a running service and, where it sends footage to a model, the owner's test key.

| Check | How | Pass |
| --- | --- | --- |
| Draft from a sentence, send footage | with the write key and `CUTROOM_OP_FILMS_DIR` | one memory; the sent files are analysed |
| A local model | choose one in Settings | the context limit is passed; answers are capped |
| Last-frame gap fill | needs Hearth to offer capability `last-frame` | off until then |
| FCPXML from Final Cut | a file written by Final Cut itself | usable results |
| Handoff files in their editors | open the folder in Final Cut, Resolve and Premiere | the cut arrives as the Read me says |
| Camera sync | two cameras of one real event, with an assistant key | angles line up by sound |
| Desktop packages | `scripts/build_desktop.sh`, `scripts/build_desktop.ps1` | each installer driven on its own OS |

## 3. Large items (not started, on purpose)

Each needs its own plan file in `docs/design/` before code.

| Item | What | Where and how |
| --- | --- | --- |
| Direct play | **closed 2026-12-28, not built** | why, and the preview copies built instead (engine patch 0018): `14_direct_play_plan.md` §1 |
| Compound clips | **built 2026-12-28** (engine patch 0021) | model, limits and what is left out: `16_compound_clips_plan.md` |
| Smaller desktop package | the Linux package ships tools it could fetch or share | plan 07 card `desktop-slim`; `scripts/build_desktop.sh`, `apps/desktop/` |
| PostgreSQL server build | the server build on PostgreSQL, desktop keeps SQLite | suite shared platform plan §7.1: plan and docs first, then one contract test suite run on both stores (`crates/cutroom-core/src/store/`, `crates/cutroom-tools/src/store.rs`), compose overlay, setup, data move, backup |
| AI masks | masks of people and objects through OpenProcessor segmentation | plan 07 wave 8 (decision D6); blocked until the owner accepts the mask model's licence and OpenProcessor offers video masks |
| macOS and Windows packages | built and driven by a person | `docs/release/desktop_checklist.md`, skill `tauri-desktop` |
| Small follow-ups | the Final Cut folder's `Read me.txt` says it was exported from Scarlet (engine text) | a patch in `engine/patches/` |

Waiting on the owner: OpenProcessor write access for library ingest beyond a personal
key (D8).

## 4. Next, in order

All audio engine work is planned in [`10_audio_engine_plan.md`](10_audio_engine_plan.md).

| Item | What | Where |
| --- | --- | --- |
| Audio engine refusals | passes on the candidate; the refusal values of 1.22 and 1.23 are proven only against the fake | plan 10 §3.2 |
| Shared audio engine | `--audio-engine shared` passes the live specs against an engine of our own in the shared one's place (plan 10 §3.4) | joining OpenTranscribe's needs its network, our client's secret file and its share folder from its operator |
| OpenSpeakers sign-in | built on `lane/speech` in `open_speakers`, merges cleanly, integration tests not run. Order: (1) Hearth's `hearth_conversation.py` and `hearth_switchboard.py` must send the speech token, not Hearth's key, or its voice tools get 401; (2) merge and test the lane; (3) the owner puts one token in Hearth's `.env`, OpenCutRoom's Settings and OpenSpeakers' `.env`, in that order; (4) restart OpenSpeakers | narration works without it; until then its API is open on the home network |
| Licence labels elsewhere | OpenSpeakers' `configs/models.yaml` labels F5 Spanish CC0 (publisher: CC BY-NC 4.0, so no warning shows), and Russian and Japanese CC BY-NC (publisher: BY-NC-SA). Hearth marks FLUX home use only, stricter than the publisher on outputs, and marks LTX not home use only | those repos |

## 5. Elsewhere in the suite

These live in their own repos, with their own plans (media generation and shared platform plans in `open-suite`).

| Item | State | Next |
| --- | --- | --- |
| Playback of speech, music and sounds in Hearth's chat | fixed and deployed 2026-12-27; speech checked in a browser, the sound tool by unit tests only | ask for a sound in a chat and play it |
| Cloned voices read aloud | likely broken (from the code, untried) | lane H8 |
| OpenSpeakers job links and drafts | built on the same `lane/speech` as the sign-in | see section 4 |
| Shared PostgreSQL server, backups | built in OpenSuite; no app joined | choose a backup disk, then the OpenSoundRoom pilot |
| Music and sound settings page, create page, sharing | planned | media generation plan |

## How to work a wave

1. One seam commit, one worktree per lane under `.claude/worktrees/`, one owner of the API contract.
2. Merge with `--no-ff`. Never put a time limit on `git merge` or `git commit`.
3. Regenerate the contract: run `cargo test -p cutroom-server the_committed_openapi_contract_is_current` twice, then
   `npm run gen:api` in `frontend/`. Run `engine/prepare.sh` if patches changed. Run `npm ci` in `frontend/` and
   `cutroom-mcp/` if a lock file changed.
4. Give each lane its own Cargo target, or `touch crates/*/src/*.rs` before building: a shared one can serve another
   lane's crates.
5. `scripts/test/round.sh --expect-head <sha>`. Push only a commit that passed every tier.
6. Tests that run a fake program write it with `cutroom_core::fixtures::write_program`.
7. A new frontend page test must answer every request the page makes, or it fails when the page grows.
8. A new screen gets a browser spec in `frontend/e2e/` before it is called done. Unit tests missed a clipped button, a
   layout that shrank the player and a wrong route.
