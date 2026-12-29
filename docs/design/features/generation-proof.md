# Prove that making video and music works against the real services

Size: S\
Depends on: nothing

## Summary

Making a video clip and making music are in the app, on the Generate page and as tools of the assistant, but nobody has
yet recorded a run against the real models: only a picture, a short sound effect and the free-sound search were tried.
This task runs them for real, from the page and from the chat, watches and listens to what comes out, and writes down
what worked, how long it took and what did not.
It is a test and verification task. It adds test cases, not features. Anything broken becomes its own issue.
Afterwards you will know whether "generate a clip", "fill this gap" and "make music for this" can be relied on.

Checked on 2026-12-29 against `main` after 0.5.0. No generation was run while writing this plan.

## What exists today

### Tried, with a record

`docs/design/08_handoff.md` §2 (`:90-106`): on 2026-12-27 a picture was generated into a new project; the free-sound search
and a short local sound effect were run too. All three are in `frontend/e2e/live-hearth.spec.ts`, which runs only with
`E2E_HEARTH=1`.

### Not tried, or not recorded

| # | What | Page | Assistant | Code |
| --- | --- | --- | --- | --- |
| 1 | Video from words | Generate, Video | `generate_video` | `crates/cutroom-gen/src/jobs.rs` `make` |
| 2 | Video that starts from a frame of the cut | "Start from a frame of the cut" | `from_frame` | the same |
| 3 | Video that fills a gap, as a change to review | "Fill a gap" | through the timeline | `place`, `gapfill.rs` |
| 4 | Video as another take of a clip, then used | "Take of a clip", `components/takes/TakeSwitcher.svelte` | none | `record`, `POST .../takes/{take}/use` |
| 5 | Music, with a tempo and two versions | Generate, Sound, Music | `generate_music` | `sound.rs` |
| 6 | Music put into the cut | "Add to the cut" under Queue | `at` | `POST .../gen/sound/place` |
| 7 | Cancelling a video and a piece of music | Queue, Cancel | none | `provider.rs:293`, `cancel_sound` |

All of it has unit tests with fake servers (`crates/cutroom-gen/src/**/tests.rs`). Those show that we send what we think the
service wants, not that the service wants it.

### Tools for the job

- `scripts/smoke_gen.sh` makes one picture and one 2 s video through the API and downloads both; `SMOKE_I2V=1` starts the
  video from the picture. Whether it was ever run is not recorded. Results go to `.claude/tmp/gen-smoke/`.
- `scripts/e2e.sh` with `E2E_HEARTH=1` starts a stack of its own that reads Hearth's address and key from an env file through
  Compose (`:124-131`; `E2E_ENV_FILE` names another file, `CUTROOM_SUITE_NETWORK` the Docker network, `E2E_PORT` the
  port). Arguments go to `playwright test`. `E2E_ATTACH_APP` with `E2E_PASSWORD` uses an app that is already running.
- `E2E_ASSISTANT=1` adds the model key. `frontend/e2e/support/assistant.ts`: `ask`, `askAndWait`, `ANSWER_MS` (5 minutes).

### Times that matter

| Limit | Value | Where |
| --- | --- | --- |
| A live test's own wait | 10 min | `live-hearth.spec.ts:4` |
| A picture | 25 min | `hearth/mod.rs:31` |
| Waiting for a video or sound | 1 h, asked every 5 s | `provider.rs:283-286` |
| The whole job | 2 h | `wire/generation.rs:22` |
| One tool call of the assistant | shorter; then "Not ready yet. Call … again with only job_id" | `cutroom-mcp/src/jobTool.ts:78` |

A cold model can take many minutes to load before it starts, and one card serves everything, so 10 minutes is too short for
a first video.

### Known limits, not bugs

- No Hearth model offers `last-frame`, so a gap fill starts from the shot before but does not end on the shot after
  (`08_handoff.md:41`). Then the clip can be shorter than the gap: read `gapfill.rs` for what is expected.
- Hearth cannot stop a video: Cancel only stops our waiting (`provider.rs:289`).
- Music's tempo is a wish. The page measures the result.

## Design

Three rounds, cheapest first. Stop at the first that fails and find out why before going on: a wrong address or a full card
looks the same in every later test.

1. **The service and the API:** `scripts/smoke_gen.sh`, then with `SMOKE_I2V=1`.
2. **The page:** new cases in `live-hearth.spec.ts`.
3. **The chat:** one new file with both a real assistant and Hearth.

Then a person watches and listens. A test can prove that a file is a video that moves. It cannot prove that it is any
good, or shows what was asked.

**Judging a result by machine:**

- *Video:* the engine says `ready`, kind `video`, the length asked for within half a second, and two frames (at 0.2 s and
  near the end) that are not the same picture. A model that failed quietly gives a still or black clip.
- *From a frame:* the clip's first frame is close to the frame of the cut. Compare both scaled down to 16x9 in the page
  (canvas) and allow an average difference of 25 of 255: enough to tell `bars.mp4` from anything else.
- *Music:* the length within a second, and not silent: decode the file in the browser with `decodeAudioData`; the loudest
  sample must be over 0.05.
- *Never* judge by the prompt's subject. A model may draw a green barn.

## Before you start

- **Ask the owner for a time.** It uses the shared GPU server for one to two hours, and other projects use it.
- Look at `GET /api/gen/models` first: which models are `available`, and the reason of those that are not. A missing music
  model means OpenSoundRoom is not running behind Hearth: that is a finding, not a failure of the app.
- Do not start, stop or change Hearth, OpenSoundRoom or their containers. If one is down, tell the owner.
- **Never open, print or copy an env file.** The scripts pass it to Compose by name. Do not run anything that prints the
  settled configuration (`docker compose config`, `env`), and leave addresses, host names and keys out of every report.
- Do not use the owner's own running app without asking. The stack `scripts/e2e.sh` starts is a separate one; choose a free
  `E2E_PORT`.

## Tasks

Standards: the specs go through ESLint, `npm run check` and the hooks; the files are in the tier `e2e`
(`scripts/guards/tiers.toml`, `frontend/e2e/**`) and need no new line. No Python, no new dependency. "Seen to fail first" for
a live test means: run its checks once against a deliberately wrong file (below) and see them refuse it.

### 1. Round one

- Run `scripts/smoke_gen.sh` twice (plain, then `SMOKE_I2V=1`) against the test stack. Keep the times.
- If it fails, read the server's log for the job, and Hearth's answer in it. Write down the sentence the user would see: is it
  true, and does it say what to do?

### 2. Helpers

- `frontend/e2e/support/generated.ts`: `moves(page, mediaId)`, `sounds(page, mediaId)`, `alike(page, a, b)`, and
  `finishJob(page, project)` which waits up to 45 minutes and fails **at once** when the job says failed, with its sentence.
  Today's tests wait only for "Done" and sit out the whole time after a failure.
- A test of the helpers that needs no Hearth, `frontend/e2e/generated-checks.spec.ts`: `moves` is true for `bars.mp4` and
  false for the picture `card.png`; `sounds` is true for `clicks.m4a`; `alike` tells `bars.mp4` from `card.png`. First
  check that `bars.mp4` really moves; if not, use `talk.mp4`. This one runs in every e2e round.

### 3. Round two: the page

Add to `live-hearth.spec.ts` (each test makes its own project; the fixtures `project` and `cut` do that and remove it):

- **a video from words:** 3 s, wait, `moves`, length, one entry in Generated files.
- **a video that starts from the cut:** in `cut`, playhead at 1 s, "Start from a frame of the cut", then `alike` with the cut's
  frame at 1 s.
- **a gap is filled:** make a 3 s gap by editing the timeline through `project.change`; "Fill a gap"; the change waits in
  Review and the timeline is **unchanged** until Keep; after Keep a clip lies in the gap and no other clip has moved.
- **a take is used:** "Take of a clip" on the selected clip; the timeline is unchanged; choose the take in the clip's takes;
  the clip shows the new media, with the same place and length on the timeline.
- **music:** 20 s, 100 BPM if the model takes a tempo, two versions if it makes several; both play; `sounds`; the measured
  tempo or "Tempo unclear" appears.
- **music into the cut:** "Add to the cut", then Review, Keep; a clip on the track Music.
- **cancel:** start a video, cancel it while it waits or runs; the row says Cancelled, no file joins the media bin in the next
  30 s, and a second job can start.

Skip a case with `test.skip(condition, reason)` only when `GET /api/gen/models` says no model has the capability, and name the
model's reason: a skipped case must be written in the record as **not proven**.

### 4. Round three: the assistant

- `frontend/e2e/live-assistant-generation.spec.ts`. Its name matches the pattern for assistant specs
  (`frontend/playwright.config.ts:22`); it must also be left out when `stack.hearth` is off: add that line.
- "Generate a 3 second video of waves on a beach and add it to the project's media. Do not change the timeline."
  Then: one new video in the bin, `moves`, the timeline's version unchanged.
- "Generate 20 seconds of calm piano music and put it under the video from the start." Then: a change in Review, a clip on
  Music, and exactly **one** `gen_sound` job.
- For both, count the jobs in `/api/jobs?project=`: the assistant must wait with `job_id` and not start a second one. That is
  the likeliest thing to go wrong with a slow model.
- Wait up to 45 minutes; the default `ANSWER_MS` is too short.

### 5. A person watches

Save the results before the fixtures remove the projects: `testInfo.attach` puts them in Playwright's report. The owner looks
at each video and listens to the music, with this list: does it show what was asked; is there flicker at the first frame of
the gap fill; does the join with the shot before look right; does the music start and stop cleanly; is the licence shown on
the page the right one for that model.

### 6. The record

- `docs/design/08_handoff.md` §2 is changed by the coordinator, not in this lane. Hand over the lines: date, commit, what was
  tried, model names, times (cold and warm), what was not proven and why. No address, no host name.
- Update the comment at the top of `live-hearth.spec.ts`. In `docs-site/docs/user-guide/generating.md`, correct any time
  or limit that turned out wrong.
- One GitHub issue for each fault, with the sentence the user saw and the step that failed. Issues are public: no benchmark
  tables without the owner's OK.

## Security and privacy

- Prompts are made up; frames come from the fixtures (`bars.mp4`), never the owner's footage.
- Everything stays between the test stack, Hearth and, in round three, the assistant's model provider.
- Secrets as in "Before you start". Before attaching a log or a screenshot anywhere, look for addresses in it.
- Projects, jobs and containers the run made are removed at the end (`scripts/e2e.sh` does this on its own; after `smoke_gen.sh`
  delete the project it names, and `.claude/tmp/gen-smoke/`).

## Done when

1. Each of the seven rows above has a result: works (with model, date and commit), or an issue with its cause.
2. The new live tests passed **twice**: once with cold models, once warm.
3. The assistant made a video and a piece of music with one job each.
4. The owner has seen the videos and heard the music.
5. Without `E2E_HEARTH=1` the normal e2e run does not try any of the live cases, and `generated-checks.spec.ts` passes in it.

**Needs a person and real models:** all of it except task 2.

## Traps

- **"Done" is not proof.** A job succeeds when a file was imported. A black clip, a still, or silence imports perfectly.
- **One model proven is not all of them.** With no model chosen, the page takes the first usable one. Record which ran.
- **A warm model hides the failure users meet.** The first request after a while is the one that runs into limits.
- **Cancelling does not free the GPU.** After the cancel test the next job waits for the video nobody wants. Run it last.
- **Tests at the same time share one card.** Live specs run alone (`frontend/playwright.config.ts:16`); do not raise the
  workers.
- **A skipped test looks green.** The record must count skipped cases as not proven.
- **Making a limit longer to get a pass.** If a real wait is longer than a limit in the app, that is the finding: users hit it
  too. Change the test's wait only.
- **An attached app may be older than the checkout.** With `E2E_ATTACH_APP`, compare its version under Settings, About first.

## Judgement calls for the owner

- **J1. Which models must be proven?** Recommended: the one used when none is chosen, for each of video and music, plus the
  one the owner likes best. All models would take a day of GPU time.
- **J2. Should the live tests be part of each release round?** Recommended: one of them (a video from a frame, warm), run by
  hand before a release. The rest after a change to `cutroom-gen` or to Hearth.
- **J3. If a fault is in Hearth or OpenSoundRoom,** who fixes it? Recommended: an issue in that project, and here only a
  clearer sentence for the user. Their repositories are read-only from this one.
- **J4. Keep the results?** Recommended: one short clip of each kind outside the repo, so a later run can be compared by eye.
  Not in git: they are large, and some models' licences allow home use only.
