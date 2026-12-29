# Handoff: where things stand, and what is left

State on 2026-12-29, written so a fresh session can pick up any item alone. Read the root `CLAUDE.md`, then this page.
Lane cards are in [`07_upstream_and_ai_media_plan.md`](07_upstream_and_ai_media_plan.md) and
[`09_medium_items_plan.md`](09_medium_items_plan.md); older open items are still in
[`06_next_steps.md`](06_next_steps.md).

## Where things stand

- **Released:** 0.5.0 on 2026-12-29 (the Docker image alone): Scarlet v0.1.1683, 360° view controls, Send while
  dictating, study results on the Styles page, and the engine's own image generators switched off
  ([20](20_scarlet_1683_features_plan.md)). 0.4.1 the same day fixed PostgreSQL beside another stack's database and
  adjustment clips asked of the assistant. 0.4.0 had compound and adjustment clips, PostgreSQL, preview copies,
  dictation, HTTPS and our side of AI masks.
- **Left of plan 20:** originals beside finished videos, words while you speak on the built-in transcriber, and an
  image-generator picker (lanes 5 to 7). Untried by a person: real 360° footage, a real microphone with Send, one real
  style study.
- **Scarlet fork:** github.com/davidamacey/scarlet, public; `opencutroom/v0.1.1683` is one commit per patch with
  `OPENCUTROOM.md`, and `upstream/*` are small fixes ready as pull requests. Drafts are in
  `.claude/work/scarlet-upstream/`. **Nothing is opened on the original project until the owner asks.**
- **Engine:** Scarlet v0.1.1683 with the patches of `engine/patches/` (`0001` to `0027`;
  `opencutroom/fixes-v0.1.1683` in the Scarlet checkout).
- **Updates:** a new engine migrates the library's database. Back up before updating an install:
  `./opencutroom.sh backup`. An update leaves an install on SQLite; only `./opencutroom.sh database move` moves it.

**Audio engine:** its plan is [`10_audio_engine_plan.md`](10_audio_engine_plan.md). On 2026-12-28 it was proven against
the release candidate (build 0.8.0, contract 1.25), and the fixes to the emotion reading, the summary line and
`engine-models` that came out of it are in 0.4.0. On 2026-12-29 dictation was tried through an engine of our own with
the built-in transcriber switched off (`dictation.spec.ts` passed; Whisper large-v3-turbo). Not seen from a real engine:
a refusal. The released 0.4.1 app was tried on the shared engine the same day: sign-in, words with times, two
speakers, sound events and dictation passed; it offers no noise removal (the model is not installed there).

## Waiting on others

| What | Waits on |
| --- | --- |
| AI masks that work | OpenProcessor's SAM 3 mask service: points and a box as prompts, and a mask on every frame followed (plan 12 §3). Then an adapter to what it speaks, or it answers [13](13_mask_contract.md). On 2026-12-29 its unreleased branch made real SAM 3 masks from clicks or words on single pictures; nothing follows one through a video yet ([19](19_desktop_and_ai_masks_plan.md) part B); the owner put this after the release, with video analysis |
| A published audio engine image, so that setup can pull one | OpenTranscribe's release (plan 10 §3.6) |
| Joining a shared audio engine | its operator: the network, our client's secret and the shared folder |
| Desktop packages | a person on each system. The newest Linux packages are those of 0.2.1; none is published for Windows or macOS. They have not been installed and driven (`docs/release/desktop_checklist.md`) |
| Gap fills into the next shot | Hearth offering the `last-frame` capability |
| Library ingest beyond a personal key | the owner and OpenProcessor (D8) |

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
| AI masks | no service to make one. At most 60 s of a file at once and four subjects; marks are lost on a reload; not on compound clips or adjustment clips; Final Cut, Premiere, OTIO and EDL files carry no mask |
| PostgreSQL | a backup restores only onto the same kind of database; the desktop app stays on SQLite |
| Dictation | words appear after you stop, not while you speak ([plan](18_dictation_plan.md) phase 2 waits for an unrecorded live session from OpenTranscribe); tried with the built-in transcriber and our own engine, not on a phone, a headset or the desktop apps; a browser on another computer needs HTTPS, off by default |
| HTTPS | the sign-in cookie is not marked `Secure`, and the same port still answers plain HTTP |
| Preview copies | without a GPU, only videos taller than the preview, one at a time; a long 4K recording can take hours. `SCARLET_SOFTWARE_PROXIES=0` turns them off |
| Adjustment clips | engine patches 0020 and 0023 (transform, mask and blend: [plan](17_adjustment_extras_plan.md)). No chroma key, steadying, tracked window or AI mask, on purpose; a track's own effects do not reach it. A transform enlarges the finished picture, so footage larger than the video is softer than with the clip's own size. The GPU preview helper draws a plain punch-in (size and place, unturned, that keep the frame covered) and refuses a stretch with anything else, so FFmpeg draws that. Sharpen, grain and noise reduction look stronger in the small preview |
| Compound clips | engine patches 0021 and 0022. Driven in a browser by `frontend/e2e/compound.spec.ts` (exports, preview playback, open, undo, take apart) on 8 s of 360p footage, and by hand on 90 s of 800p film. Three deep; no captions inside. Changed as a whole (graded, masked, retimed, faded), its part is drawn again for every section that shows it, so long ones preview slower; in HDR it is drawn in standard range. AI masks, takes, smooth slow motion, sound clean-up and replace are not offered on one, nor on clips inside while it is open. Other editors get the clips inside |
| Keyframe curves | no curve choice for speed or sound keys; the Resolve preset keeps Q, W and Y |
| FCPXML import | never read a file written by Final Cut itself; titles, effects and colour are listed as left out |
| Fit music | one join per song; refused when the bars are unclear or the song is retimed. Unclear bars are common: the engine wants a low-end accent on one beat of each group, and 6 of 8 real CC0 songs tried on 2026-12-28 were refused |
| Smooth slow motion | copies are 8-bit (HDR tags kept); Log and see-through video are refused; about 1.4 frames a second at 720p on a busy host, so a minute of HD can take an hour |
| Sound generation | no key, lyrics or seed fields on the page; "Waits in Review" is forgotten on a reload, so **Add** can be pressed twice |
| Free sound search | the credit line is shown and kept with the file (see the file's details) but not put on the closing card; Freesound files are its MP3 previews; adding twice imports twice |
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

With a real model (Claude Haiku 5.5, API key, 2026-12-29; `frontend/e2e/live-assistant-edits.spec.ts` and
`live-assistant-speech.spec.ts`): compound clips made, edited inside and taken apart; an adjustment clip (two times out
of three; once the clip was split and graded instead); cuts by what is said; captions; titles; music fitted; a still
placed and moved; speed; a vertical version; one full script brief with follow-ups; a home movie with `/family-film`;
`/spoken-cues`, where a spoken line asking it to delete, search and export became a to-do. Seen short of the mark: the
brief asked for 90 s and got 49 s (the script filled no more, and it said so), one export peaked just over 0 dBFS, and
the home movie came out quiet (-20 LUFS). Music ducking under speech inside a compound clip is proven by a unit test
only. Transcribing 4 minutes of film on a heavily loaded CPU took over 40 minutes.

Still to try. Most need a running service and, where footage goes to a model, the owner's test key.

| Check | How | Pass |
| --- | --- | --- |
| AI masks with a real service | gate M of plan 07, on OpenProcessor's service | the mask follows through trims, speed and export |
| The assistant's dialogue pass and Double-check on spoken directions | a recording that says something to the editor which is not an edit | nothing but an edit or a to-do comes of it |
| `database undo-move` on an install that holds real work | after a `database move` (done on the owner's install on 2026-12-29: what moved was read back the same) | the app is on SQLite again with everything from before the move |
| The suite's database server | `docker-compose.suite-db.yml` against OpenSuite's server | a new install, a backup and a restore |
| Draft from a sentence, send footage | with the write key and `CUTROOM_OP_FILMS_DIR` | one memory; the sent files are analysed |
| A local model | choose one in Settings | the context limit is passed; answers are capped |
| Last-frame gap fill | needs Hearth to offer capability `last-frame` | off until then |
| FCPXML from Final Cut | a file written by Final Cut itself | usable results |
| Handoff files in their editors | open the folder in Final Cut, Resolve and Premiere | the cut arrives as the Read me says |
| Camera sync | two cameras of one real event, with an assistant key | angles line up by sound |
| Desktop packages | `scripts/build_desktop.sh`, `scripts/build_desktop.ps1` | each installer driven on its own OS |

## 3. Large items left

Each needs its own plan file in `docs/design/` before code, where it has none.

| Item | What | Where and how |
| --- | --- | --- |
| Smaller desktop package | the Linux package ships tools it could fetch or share | [19](19_desktop_and_ai_masks_plan.md) phase A-2; `scripts/build_desktop.sh`, `apps/desktop/` |
| macOS and Windows packages | built and driven by a person | [19](19_desktop_and_ai_masks_plan.md) phases A-3 and A-7; `docs/release/desktop_checklist.md`, skill `tauri-desktop` |
| The Rust audio engine inside the desktop packages | Linux first, after a measured go or no-go; the engine is built for Linux only today | [19](19_desktop_and_ai_masks_plan.md) phases A-4 to A-6 |
| AI masks, phases B to E | keep in frame, the real service, brush, edges, cut-outs with alpha, and the assistant's `mask_subject` | [19](19_desktop_and_ai_masks_plan.md) part B; background in [12](12_ai_masks_plan.md) |
| Upstream pull requests and `pin-2` | our fixes offered to Scarlet (the owner's OK for each); theirs taken once merged | `06_next_steps.md` §8, plan 07 §2 |

Closed: direct play is not built, and preview copies were built instead ([14](14_direct_play_plan.md) §1).

## 4. Next, in order

All audio engine work is planned in [`10_audio_engine_plan.md`](10_audio_engine_plan.md).

| Item | What | Where |
| --- | --- | --- |
| Next release | the PostgreSQL fix on `main`, with whatever else is finished by then | `docs-site/docs/developer-guide/releasing.md` |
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
| Shared PostgreSQL server, backups | built in OpenSuite; OpenCutRoom can join it from 0.4.0 (`docker-compose.suite-db.yml`), not recorded as tried | choose a backup disk, then the OpenSoundRoom pilot |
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
