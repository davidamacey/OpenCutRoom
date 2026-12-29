# 20. Taking up Scarlet v0.1.1666 to v0.1.1683

**Status (2026-12-29):** lanes 1 to 4 are built and released in 0.5.0; lanes 5 to 7 are not (plans in `features/`). Written before the build: it assumes the pin has moved to `v0.1.1683` with our patches
rebased (`engine/scarlet_pin.md`, "Update"); that is separate work.

The owner asked to fold the new features in: their engine code, our page. Everything below was found by reading the diff
between the two tags and our code. **No feature was run**, except that the FFmpeg in our 0.4.0 image was asked which
filters it has. Paths marked S are in Scarlet at `v0.1.1683`; the others are ours.

## 1. What each change means for us

| Change (Scarlet PR) | Verdict |
| --- | --- |
| Faster local dictation (#1922) | works by itself |
| Send while speaking (#1922) | page work, lane 2 |
| Words while you speak, local (#1922) | page work, lane 6 |
| 360° reframing (#1923) | the assistant can do it by itself; hand controls are lane 4; one fix in our compound clips, lane 1 |
| Learn a style from finished videos (#1916) | better studies by themselves; showing what was learned is lane 3, originals lane 5 |
| More image generators (#1920) | nothing new in Docker by itself; a guard in lane 1, a picker in lane 7 |
| Export names, drop-frame timecode, transfer sizes (#1921) | works by itself |
| Backup fixes (#1921) | not applicable: our page has no Scarlet project backup |
| Soundtrack pieces kept (#1914), selective grades (#1894) | works by itself |
| Preview copies and readings reused across projects (#1908, #1909), previews kept when only file times change (#1911) | works by itself; one merge check, lane 1 |
| Watch clips after a start (#1910) | works by itself |
| First dialogue page (#1912) | not applicable in Docker: it is for CrisperWhisper on Macs with much memory; the image has whisper.cpp |
| First monitor picture (#1915) | not applicable: a change to Scarlet's React page. Ours already shows the engine's still until the stream has a frame (`components/player/Player.svelte`, `still`) |
| Working timer through hand-offs (#1918) | not applicable: our page shows no such timer |
| #1883, #1913, #1919 | tests only |

"Works by itself" means the path was traced from the engine to a route or tool we already use.

## 2. The features in detail

### 2.1 Dictation

**Engine.** `/speech` as before, and two new routes, `/speech/local/preview` and `/speech/local/final`
(S `apps/server/src/routes/notes.ts:100`); the client's `speechToText(audio, { local })`
(S `packages/shared/src/client.ts:649`). The local routes refuse with 409 `local_dictation_changed` unless the
transcriber is local, and also when it is a custom program; a preview further needs the bundled whisper.cpp and is at
most 512,000 bytes (`notes.ts:107-118`). A final identical to its last preview reuses that reading
(S `transcribe/dictation.ts:299`). The faster reading is in whisper-cli, which our `Dockerfile` builds from the pin with
Scarlet's `build-whisper.mjs`; no patch of ours touches it.

**Ours today.** `frontend/src/lib/dictation/` records with `MediaRecorder` and sends the whole recording to `/speech`.
`Composer.svelte` disables **Send** while dictating.

- **Send while speaking:** no new route. Send stops the recording, waits for the words, and sends. Plan 18's rule is that
  words are never sent by themselves; here the user pressed Send, but unread words do go. See question 1.
- **Live words:** plan 18 §4 waits on OpenTranscribe. The preview route gives them now for installs on the built-in
  whisper.cpp. With OpenTranscribe set, `transcription.rs` makes the transcriber `custom`, so the engine refuses
  previews and the page must stay with `/speech`.

**Privacy and cost:** nothing goes to a cloud. The first dictation downloads the same 190 MB model as now. Previews read
again and again on the CPU while the user speaks, beside renders.

### 2.2 360° footage

**Engine.** `sphericalCamera` on a media clip: `{yaw, pitch, roll, fov, keyframes?}` in degrees
(S `packages/timeline/src/sphericalCamera.ts`, `timelineSchema.ts:212`), set with `updateClip` or `addClip` and cleared
with `null`. Trims move its keys (`ops.ts:425-439`, `:669`). A file is 360° when `MediaAsset.projection` is
`"equirectangular"` (`mediaSchema.ts:167`). Older imports are probed again when a change needs it
(`services/changes/propose.ts:155`, called from `routes/changes.ts:41`). The page saves through that route
(`timeline/save.ts`, `proposeChangeSummary`), so it gets this too. A source frame at an angle:
`GET /media/:id/frame?sphericalCamera=yaw,pitch,roll,fov` (`routes/media.ts:784`). The assistant has it in `media_frame`,
`project_get` and the timeline ops (S `packages/mcp/src/inspection-tools.ts:933`, `:188`, `timeline-validation.ts:172`),
all of which `cutroom-mcp/src/server.ts` passes on.

**What is recognised** is narrow (S `packages/render/src/probe.ts:160`): `.mp4`, exactly 2:1, one video stream, not
stereo, with embedded spherical metadata and no rotation. Camera files (`.insv`, `.360`) and exports without the metadata
are not; they must be stitched and exported by the camera maker's program first.

**Programs.** It needs FFmpeg's `v360`, `sidedata` and `sendcmd` (S `packages/render/src/spherical.ts:23`). All three are
in the 0.4.0 image (FFmpeg 7.1.6), with the side-data types they use.

**Limits.** The preview decodes the original, not a preview copy, and the native preview falls back
(`nativePlan.ts:541`), so 5.7K footage will play slowly until its stretch is rendered. Final Cut, Premiere and Resolve
handoffs list the view as something only the rendered film has (`handoff.ts:304`).

**A fault in our own patch.** `quicker()` in patch `0021` (`compoundPlay.ts`) retimes the keys of a clip inside a
compound clip that plays at another speed. It does not know `sphericalCamera`, so a moving 360° view would run at the
wrong speed there. Trims are safe: they use `trimHead`. Found by reading; the lane writes the failing test first.

**Privacy:** frames the assistant looks at go to the chosen model, as with any `media_frame`.

### 2.3 Learning a style from finished videos

**Engine.** A study compares all its videos and leaves a `review`: rules, the videos that show each, whether an original
revealed it, and a note (S `packages/shared/src/learn.ts:114-135`). `needsStudy` says the videos changed since. A video can
be the original recording of a finished one (`originalFor`, `:53`). Videos cannot change during a run (409
`learn_running`). `GET /learn/:id/videos/:videoId/transcript` gives what is said.

Speech is read by the local transcriber only, never a cloud one (S `services/learn.ts:306`). On an install set to
OpenTranscribe that is the user's OpenTranscribe engine (`getReadBackProvider`), so the sound of reference videos goes
there.

**Ours today.** The Styles page (`components/styles/StudyPanel.svelte`, `lib/styles/`) already studies all ready videos
together, answers questions and saves. The better prompt, the transcript and the closing pictures reach it by themselves.
It does not show `review` or `needsStudy`, and cannot pair an original.

**Originals.** `originalFor` is accepted only with a path on the server, not with an upload (S `routes/learn.ts:108-125`).
The path route needs the editor's token and an engine that is not headless, which is how we run it (`supervisor.rs:9`),
and our `import_guard.rs` holds the path to the media folders. So the page can offer originals from server folders with no
engine change; uploads need a small patch.

**Privacy:** `framesNotice` and the docs already say that frames, measurements and what is said go to the chosen model.
An original adds footage nobody has published: the notice must name it. A cloud model gets it only when the user picks one.

### 2.4 Image generators

**Engine.** The assistant's `image_generate` (S `packages/mcp/src/graphics-tools.ts:867`) existed before, for Gemini.
Now "auto" also takes a signed-in Codex with image generation, and OpenRouter, custom and LM Studio models that report
image output can be **picked** (S `packages/shared/src/capabilities.ts:417`, `:482`, `:498`; setting `imageGeneration`).
The host then calls the provider itself with the prompt and reference pictures (S `apps/agent/src/runners/image.ts:73`).

**Ours today.** We make pictures through Hearth (`generate_image`, `cutroom-mcp/src/tools.ts`), with licences shown.
`cutroom-mcp/src/server.ts:88` passes Scarlet's generator on when there is one. No page control sets it, and
`import_guard.rs` refuses the setting from the page.

- **Docker:** the image ships neither Codex nor Gemini, so "auto" finds nothing and nothing changes.
- **Desktop app:** it finds the user's own programs (`apps/desktop/src-tauri/src/platform.rs:18`). A signed-in Codex
  would start to be used, sending prompts and project frames to OpenAI with no control in our page. It already holds for
  Gemini. That breaks "only footage the owner picks goes to a cloud model", so lane 1 turns it off.
- With both, the assistant would have two tools for one job, and one ignores "generation models are read from Hearth".

### 2.5 Exports and speed

- **Exports.** Names are made unique and fitted to length in the engine (S `services/handoff.ts:75-88`), and a recording
  that starts at zero keeps drop-frame timecode for Premiere (`:117`). `exports/handoff.rs` writes what the engine names,
  so it gets both. The matching fix in Scarlet's desktop shell is not needed: ours refuses a name given twice, creates
  each file anew and cuts names to 180 bytes (`exports/handoff.rs`, `names.rs`).
- **Speaker turns.** Reuse across projects (S `services/recordingSpeakers.ts:276`) and our outside turns (patch `0014`)
  change the same function. The new `keep` helper must save through our `inTurn` and yield to turns already given, or a
  late analysis could replace OpenTranscribe's. Check it in the rebased branch.
- **Database.** The engine's database gains a table and an index (S `db.ts:314`, `dbMigrations.ts:670`). The release notes
  should say to run `./opencutroom.sh backup` first.
- **Disk.** Kept soundtrack pieces add about 27 MB for a 10-minute video, by Scarlet's figures.

### 2.6 Where our patches meet the new code

No patch touches `learn.ts`, `notes.ts`, `dictation.ts`, `soundParts.ts`, `gradeSelection.ts`, `spherical.ts` or
`build-whisper.mjs`. The overlaps to read with care:

| New code | Patches |
| --- | --- |
| 360° in `graph.ts`, `nativePlan.ts`, `ops.ts`, `timelineSchema.ts` | 0005, 0008, 0010, 0013, 0017, 0019, 0020, 0021, 0023 |
| `handoff.ts` (both) | 0002, 0007, 0008, 0021, 0024 |
| `recordingSpeakers.ts`, `capabilities.ts`, agent host providers, `probe.ts`, `dbMigrations.ts` | 0014 |
| preview copies: `proxy.ts`, `sourcePreviews.ts` | 0018 |

The six files copied from `apps/web/src/lib` did not change between the tags; only the tag in their headers moves.

## 3. Lanes

In order of value to the user against cost. All start after the pin has moved. New test files fall under tiers that exist
(`scripts/guards/tiers.toml`), so that file does not change.

### Lane 1. Settle the pin (S) — next release

- **Engine** (on the fixes branch, then `engine/export_patches.sh`): `quicker()` retimes `sphericalCamera` keys; the
  speaker-turn check of §2.5.
- **Service:** `cutroom` sets the engine's `imageGeneration` to `off` when the engine is ready, through
  `EngineClient::update_settings`: a small module beside `crates/cutroom-server/src/transcription.rs`, called where
  `background.rs` calls that one.
- **Tests:** Scarlet's own vitest for the two engine points, each seen to fail first; `unit` for the setting (sent when
  the engine is ready, tried again when it was not).
- **Docs:** `user-guide/generating.md`: pictures come from Hearth only.
- **Needs a person or model:** no.

### Lane 2. Send while speaking (S) — next release

- **Files:** `components/chat/Composer.svelte`, `DictateButton.svelte`, `lib/dictation/dictation.svelte.ts`;
  `docs/design/18_dictation_plan.md` §1.
- **Behaviour:** Send (or Enter) during a recording ends it, waits for the words and sends the message once. It does
  **not** send, and keeps the draft, when the reading fails or hears nothing, when the box is full, when the text was
  edited meanwhile, or after Esc or Discard. The other boxes keep today's behaviour.
- **Tests:** `unit` for each of those cases; `e2e` in `frontend/e2e/dictation.spec.ts` with its stubbed `/speech`.
- **Docs:** `user-guide/dictation.md`.
- **Needs a person:** one try with a real microphone.

### Lane 3. Show what a study learned (S) — next release

- **Files:** `components/styles/StudyPanel.svelte`, a new `StudyReview.svelte`, `lib/styles/styles.ts`.
- **Behaviour:** a list of the rules, each with "in 3 of 4 videos" and "from the original" where true, and the note. When
  `needsStudy` is set and a draft exists, the page says the videos changed and offers **Study again**. The text comes from
  a model, so it is shown as plain text.
- **Tests:** `unit` for the counts and states; `e2e` in `frontend/e2e/styles.spec.ts` with a stubbed study.
- **Docs:** `user-guide/styles.md`.
- **Needs a real model:** one study of two or three finished videos.

### Lane 4. The 360° view by hand (M) — next release

- **Files:** new `components/inspector/SphereGroup.svelte` and `lib/inspector/sphere.ts`; `PictureSection.svelte`;
  `components/media/MediaRow.svelte` and `MediaDetailsDialog.svelte` for a **360°** mark.
- **Behaviour:** left and right, up and down, tilt and field of view, with keys, built from the existing `NumberField` and
  `KeyList`. Values between keys come from `sphericalCameraAt` in `@scarlet/timeline`, not from maths of our own. Shown
  when the file has `projection`; for an older 2:1 `.mp4` it is offered, and the engine's refusal is shown in words. A
  setting change is seen through the still we already draw. Dragging in the picture is left out.
- **Tests:** `unit` for the ops, the keys and the turn across the seam; `e2e` in a new `frontend/e2e/sphere.spec.ts` with a
  small tagged fixture (S `apps/server/src/inspection.test.ts:153` shows how to write the tag), which checks that the
  picture changes and an export succeeds.
- **Docs:** `user-guide/media.md` (what is recognised, how to export from the camera program), `keyframes.md`.
- **Needs a person and a model:** real 360° footage, to judge the preview's speed and the turn directions; one request to
  the assistant ("follow the rider").

### Lane 5. Originals beside finished videos (M) — later, after lane 3

- **Files:** those of lane 3, plus `lib/styles/study.svelte.ts` and the server folder list, moved out of
  `components/media/ImportDialog.svelte` into a component both use.
- **Behaviour:** **Add the original** on a finished video, from a server folder. Removing or leaving out a finished video
  handles its original (the engine refuses one alone, `missing_finished_video`). The privacy notice names originals.
- **Tests:** `unit`; `e2e` in `styles.spec.ts`; `unit` in `import_guard.rs` for a body with `originalFor`.
- **Docs:** `user-guide/styles.md`. **Needs a real model:** a pair of one finished video and its recording.

### Lane 6. Words while you speak, on the built-in transcriber (M) — later, after lane 2

- **Files:** `lib/dictation/` (new `liveWords.ts` and an `AudioWorklet` module), `DictateButton.svelte`, plan 18 §4.
- **Behaviour:** the rolling window and pacing of S `apps/web/src/lib/localDictation.ts`. That file imports Scarlet's own
  client and recorder, so it is ported with credit, not copied. Raw samples come from an `AudioWorkletNode`: Scarlet's
  `ScriptProcessorNode` is deprecated. The words show under the box; only the final reading goes into it. The first 409
  ends previews for that recording, and the final goes to `/speech`.
- **Check first:** the page's content security policy lets the worklet load; how long one preview takes on an 8-core
  machine while a render runs. Over a second, leave it off by default.
- **Tests:** `unit` for window, pacing and fallback; `e2e` with stubbed previews. **Docs:** `user-guide/dictation.md`.
- **Needs a person:** a real microphone.

### Lane 7. Choosing an image generator (M) — leave out

A picker in Settings, `imageGeneration` allowed in `import_guard.rs`, a cloud notice, and one rule for which of the two
tools the assistant uses. Only after question 2.

### Order

Lanes 1, 2, 3 and 4 touch different files and different docs pages, so they can run together. Lane 5 follows 3 and lane 6
follows 2, because they share files. The coordinator alone edits `CHANGELOG.md`, `08_handoff.md` and the README, and runs
one test wave on the merged tree.

**Left out of the next release:** 5 (server folders only, and it needs a real pair to judge), 6 (CPU cost not measured), 7
(Hearth already does the job, and it opens a cloud path).

## 4. Standards

| Rule | Applies to | Checked by |
| --- | --- | --- |
| Svelte 5 runes, TypeScript, existing parts first | 2 to 6 | `npm run check`, lint hooks, review for duplicates of `NumberField`, `KeyList`, the file list |
| Rust: `clippy`, no blocking, bounded calls | 1 | hooks; `update_settings` already has its timeout |
| API: no new `/api` route | all | `openapi.json` unchanged |
| Database: no change to our own store | all | no migration in the diff |
| Scarlet: patch only for bugs, nothing upstream without the owner | 1 | `export_patches.sh`, review |
| Privacy | 1, 3, 4, 5 | the notice beside each control; the `imageGeneration` test |
| Docs change with behaviour | all | review |

Read before coding: FFmpeg's `v360` filter (<https://ffmpeg.org/ffmpeg-filters.html#v360>) for lane 4, and MDN on
`AudioWorkletNode` (<https://developer.mozilla.org/en-US/docs/Web/API/AudioWorkletNode>) for lane 6.

## 5. Questions for the owner

1. **Send while speaking:** may Send during a recording send words nobody has read? Recommended: yes, since the user
   pressed Send; plan 18 then says "never sent unless you press Send".
2. **Scarlet's own image generators:** keep them off, with Hearth as the only source? Recommended: yes.
3. **Originals:** are server folders enough, or should uploads work too? Uploads need a small engine patch, which could
   also be offered upstream.
4. **360°:** is there real footage to test with? Without it, lane 4 can be built but not judged.
