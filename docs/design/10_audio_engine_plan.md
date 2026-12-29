# The OpenTranscribe audio engine as OpenCutRoom's audio backend

**Status (2026-12-28):** the client is built and released (0.3.0). Still open: what §3 lists, above all the published engine image and a shared engine.

State on 2026-12-28, for a fresh agent. The owner wants this engine, once it is released, to do all of OpenCutRoom's
sound work: words, speakers, clean-up, separation and sound facts. The client is in release 0.3.0; section 2 says what
is proven against which engine.

## 1. How it fits together

- One client, `crates/cutroom-suite/src/audio/`, speaks the engine's gRPC contract. The contract is copied unchanged
  into `crates/cutroom-suite/proto` and pinned in `engine.pin`. No call is made for a feature the engine does not list.
- `crates/cutroom-suite/src/voice/` turns clean-up and separation into a change to review. `audio/facts.rs` gives the
  sound facts. `crates/cutroom-server/src/transcription.rs` gives the words to the editing engine.
- Sound goes through one folder that both mount; the engine only reads it.
- Setup (`scripts/suite.sh`) offers our own engine, a shared one, or none. `scripts/engine-models.sh` installs models by
  running the engine's own `models` command. No model is ever in an image or an installer (owner's rule).

## 2. What works today

Proven on 2026-12-28 against the release candidate, image `opentranscribe-engine:v0.7.0-rc1` (build 0.8.0, contract
1.25), on an RTX A6000 limited to 12 GB, with an install of our own made by `setup-opencutroom.sh`.

| Path | Proof |
| --- | --- |
| Words with times, two speakers, loudness, clean-up, laughter | `frontend/e2e/live-engine.spec.ts` |
| Separation: keep one described sound, or take it out (fixed seed) | `frontend/e2e/live-separation.spec.ts` |
| A transcript through our engine, a cut by a word, an export | `frontend/e2e/live-transcript.spec.ts` |
| Laughter and applause named, a described sound found, noise level, emotion | by hand, through `/api/projects/{pid}/sound-facts` and the cues route |
| All eleven abilities ready | `cutroom services` |
| Shared mode, as a named client (words as jobs) | the same three specs, against an engine of our own set up as the operator of a shared one, with the client stanza that setup prints |
| Separation converted by the engine itself, no hand step | the four converted files deleted from a copy of the models, then `engine-models sam-audio-small` |
| Models of an older engine prepared again by `engine-models` | real run (`parakeet`, `sam-audio-small`), `tests/shell/test_suite.sh` |

What the first real run of the 1.22, 1.23 and 1.25 values showed, all fixed here:

- `TurnVoice.affect` holds `angry`, `happy` and `sad` from 0 to 1 beside `arousal` and `valence` from 0 to 6. The top
  score of all of them was taken as the emotion, so it was nearly always a scale.
- A voice under its noise read `voice +-10 dB`.
- Sets installed under build 0.8.0 are `stale` or `unverified` here, and `engine-models` with no name left the ones
  outside its defaults that way, separation among them.
- The `engine-models` job named no stack, so `pull` warned that the engine would not serve our separation model.

Not shown by a real engine yet: the refusal values (`DEVICE_MEMORY_REFUSED`, `does_not_fit`, `load_failed`, the
actions and their waits). Nothing in these runs was refused. They are tested against our fake engine.

## 3. What is pending, in order

Every item starts with a test seen to fail, and ends with the live run of section 4 where it says so.

### 3.1 Contract 1.23

Built on 2026-12-27 from OpenTranscribe's `2e35cbef93` and tested against our fake engine only. How it works now:

- **What to do after a refusal** is decided in one place, `next_step` in `crates/cutroom-suite/src/audio/error.rs`, by the
  engine's action and never by its text. Wait: ask again and spend no try, for 30 minutes at most (2 minutes while the
  engine starts or stops). Counted retry: five tries in all. Final: stop.
- **An unknown reason or action** stops the work, and the message names it. This holds also for an unknown reason that
  comes with an action we know.
- **An engine before 1.23** names no action. Its calls are decided by code and reason, and its jobs by `retryable`, each
  counted as a try, as before.
- **A reason is told in our own words** (`from_reason`), because the contract keeps the engine's text for logs.
- **Noise removal** can be refused before its stream or in it; both take the same path.
- `external_transcript` is gone: pace and pauses come from our own words. `no_job` has its sentence. Nothing here reads
  the renamed `licence` field.

**Left:** the first real run, which is 3.2.

### 3.2 The release-candidate image

**Done on 2026-12-28** (section 2). **Left:** see a refusal from the real engine: lower
`OT_ENGINE__GPU__VRAM_BUDGET_MB` until separation no longer fits, and the page must say so. Run section 4 again with
the image OpenTranscribe releases.

### 3.3 Separation without a hand step

**Done on 2026-12-28** with the candidate: its model list pins the converted files, and `models convert` writes them.
Builds from before that day (`opentranscribe-engine:otfresh-run7`) cannot.

### 3.4 The shared engine

- **Proven on 2026-12-28** with an engine of our own in the shared one's place (section 2). Not joined to
  OpenTranscribe's: its test stack then had the network `otfresh-run7_engine_share`, not `ot-engine-shared`, and the
  client's secret and folder were its own files, which its operator had not handed over.
- **Unblocked by:** OpenTranscribe merging its list of clients (`./opentr.sh start prod --with-engine-share opencutroom`)
  into what the owner runs, and the owner's word to restart that stack.
- **Ours, already built:** `./setup-opencutroom.sh --audio-engine shared`, `docker-compose.engine-shared.yml`, the client
  and its secret in `scripts/suite.sh`.
- **Do:**
  1. Compare the `opencutroom` row of its `deploy/compose/engine-share-clients.tsv` with `client_stanza` in
     `scripts/suite.sh`: name, class, jobs at once. On 2026-12-27 they
     agree. The folder it mounts is `../OpenCutRoom/audio-share` unless its `ENGINE_SHARE_OPENCUTROOM_DIR` names
     another: it must be the `CUTROOM_AUDIO_SHARE_HOST_DIR` of the install that joins.
  2. OpenTranscribe makes the client's secret itself. Give setup that file with `SETUP_ENGINE_SECRET_FILE`.
  3. Named clients may now use four HTTP routes with their own key, among them `/v1/audio/transcriptions`. Our client
     still sends words as jobs (`has_http` in `audio/client.rs`, `named` in `cutroom-server/src/transcription.rs`).
     Jobs work, so change this only if it removes code.
- **Check:** `scripts/test/suite_live.sh <install>`; section 4 against the shared engine; a job here and one in
  OpenTranscribe at the same time, and both finish.

### 3.5 The owner's live app

- **Done on 2026-12-27:** an engine of its own, with the test image and the prepared models of
  `.claude/work/engine-models` in the main checkout. The settings, and the commands to stop, start and take it out, are
  in the private note `.claude/work/handoff-2026-12-27.md`.
- **Left:** put the released image in `ENGINE_IMAGE`, run `./opencutroom.sh engine-models` (it prepares again what the
  old build had installed), and recreate `ot-engine`; or, once 3.4 is unblocked, join the shared engine instead.
- **Check:** `cutroom services` in the container lists every ability as ready, or missing with a true reason; then the
  specs named in section 2.

### 3.6 For our release

- **No model weights:** OpenTranscribe's `check_image_model_weights.py` found none in the 0.2.1 image, deb and AppImage
  (2026-12-27). It is a step of [Releasing](../../docs-site/docs/developer-guide/releasing.md#no-model-weights), run by
  hand from its checkout: it is Python and reads its model list, so it is not copied here.
- **Also:** when the engine is published, name its image as the default of `ENGINE_IMAGE` in `scripts/suite.sh`, let
  setup pull it after asking, and take "it is never pulled" out of `docker-compose.engine.yml`, `.env.example` and the
  docs. Until then a user must build or load the image.

### 3.7 Later, small

- Let a user mark where the sound is (`SeparateRequest.sound_spans`).
- Try the larger SAM Audio models, and compare them by ear with the small one on real footage.
- Our own engine is asked for words over `POST /v1/audio/transcriptions`, which answered one segment for a 28-second
  recording of four sentences; the word times are right. Reported to OpenTranscribe. A named client sends a job, whose
  segments the engine splits by sentence (`punkt-tab`).

## 4. The live run

It uses a throwaway install, never the app on port 5673 and never another project's containers.

1. Tell `opentranscribe` and `openprocessor` over relay which card, how much memory and how long. Take the card with the
   most free memory.
2. Copy the tracked files into a scratch folder. There, run setup with `--prod --yes --audio-engine own` and, in the
   environment, `COMPOSE_PROJECT_NAME`, `CUTROOM_PORT`, `CUTROOM_DATA_DIR`, `CUTROOM_MEDIA_DIR`,
   `CUTROOM_AUDIO_SHARE_HOST_DIR`, `ENGINE_IMAGE`, `SETUP_ENGINE_GPU`, `CUTROOM_ENGINE_MODELS_DIR` and, for models to
   copy, `CUTROOM_ENGINE_DOWNLOADED_DIR`.
3. Start `app` and `ot-engine` with `docker compose up -d --pull never --wait`, `OT_ENGINE__GPU__VRAM_BUDGET_MB=16000`
   and a `CUTROOM_PASSWORD` made for the test.
4. `docker exec <project>-app cutroom services` lists the abilities.
5. Run the browser image on the app container's network, with `BASE_URL=http://127.0.0.1:5673`, `E2E_PASSWORD`,
   `E2E_ENGINE=1`, `E2E_SEPARATION=1` and `E2E_TRANSCRIPT=1`:
   `playwright test live-engine live-separation live-transcript`. Wait until step 4 shows
   separation as ready: the page asks once, when it opens.
6. `docker compose down -v`, then say over relay that the card is free.
