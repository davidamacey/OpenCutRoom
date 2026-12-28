# The OpenTranscribe audio engine as OpenCutRoom's audio backend

State on 2026-12-27, for a fresh agent. The owner wants this engine, once it is released, to do all of OpenCutRoom's
sound work: words, speakers, clean-up, separation and sound facts. The code is on `main` (merged 2026-12-28), not yet in a release.

## 1. How it fits together

- One client, `crates/cutroom-suite/src/audio/`, speaks the engine's gRPC contract. The contract is copied unchanged
  into `crates/cutroom-suite/proto` and pinned in `engine.pin`. No call is made for a feature the engine does not list.
- `crates/cutroom-suite/src/voice/` turns clean-up and separation into a change to review. `audio/facts.rs` gives the
  sound facts. `crates/cutroom-server/src/transcription.rs` gives the words to the editing engine.
- Sound goes through one folder that both mount; the engine only reads it.
- Setup (`scripts/suite.sh`) offers our own engine, a shared one, or none. `scripts/engine-models.sh` installs models by
  running the engine's own `models` command. No model is ever in an image or an installer (owner's rule).

## 2. What works today

Tried on 2026-12-27 against a real engine of our own, set up by `setup-opencutroom.sh`: build 0.8.0, contract 1.21,
image `opentranscribe-engine:otfresh-run7`, on an RTX A6000 limited to 12 GB, then 16 GB.

| Path | Proof |
| --- | --- |
| Words with times, two speakers, loudness, clean-up | `frontend/e2e/live-engine.spec.ts` |
| Separation: keep one described sound, or take it out | `frontend/e2e/live-separation.spec.ts`: the words are in one file and not in the other |
| Sound events, noise, pace | ran; the test recording has nothing to find |
| Joining as a named client | by hand, with an operator file |
| Models taken from a folder already downloaded | `sam-audio-small` and its encoder installed from a Hugging Face cache with nothing downloaded; `tests/shell/test_suite.sh` |

Separation needed one step that a user cannot take yet: see 3.3.

The owner's app (release 0.2.1, port 5673) has used an engine of its own with this image since 2026-12-27, limited to
16 GB. On it `live-engine`, `live-separation`, `live-narration` and `live-library` pass. With the engine stopped, the
app stays up and says that the engine does not answer.

The values of contracts 1.22 (`DEVICE_MEMORY_REFUSED`, `does_not_fit`, `load_failed`) and 1.23 (3.1) are tested against
our fake engine only. The client copies contract 1.23 and still speaks to this 1.21 engine; the live specs have not been
run again since that change.

## News since the plan was written (2026-12-28)

- **SAM Audio checksums are merged** in the engine at `e13e1a6485` for all six sets (small, base, large and their `-tv`
  variants). They are compiled into the engine, so they need an image built from that commit or later, not `otfresh-run7`.
  Setup steps for a set already downloaded: `models convert`, then `models verify`.
- **Separation varies between runs** (engine 0.8.0, `sam-audio-small`): `live-separation.spec.ts` passed 2 of 3
  repeats. OpenTranscribe says this is expected without a seed: the engine draws one for each run.
  **To do:** send `SeparateRequest.seed` (field 11), keep the seed the engine reports in the last chunk, and offer
  "run again the same" or "try another"; also expose the `preset` (fast, balanced, best). Then give the live test a
  fixed seed. Do not loosen its limits. A judge that picks the best of several seeds is on OpenTranscribe's later list.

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

- **Unblocked by:** the image tag, which `opentranscribe` sends after its test wave.
- **Do:** run section 4 with that image. It is the first real run of the 1.22 and 1.23 values. To see a refusal,
  lower `OT_ENGINE__GPU__VRAM_BUDGET_MB` until separation no longer fits: the page must say so. Not yet seen: at 5000,
  build 0.8.0 does not start at all (exit 2), and the app stays up and lists every ability as missing.
- **Then:** update the build and contract named in section 2, in [`08_handoff.md`](08_handoff.md) and in the user's
  page. Report anything odd to `opentranscribe` before it tags its release.

### 3.3 Separation without a hand step

- **The gap:** the engine loads SAM Audio from converted files (`dit`, `codec` and a manifest of each). Its own model
  list says that their checksums "are not here yet", so `models convert` has nothing to do. `engine-models` then
  says "Installed", the engine says it has nothing that may be used, and Settings shows separation as missing.
- **What was done for the test:** the engine's own `models convert --manifest <file>` with a copy of its list that names
  the four files. Their sizes and checksums, from the conversion of `sam-audio-small` at `20b65f56`:

  | File | Bytes | SHA-256 |
  | --- | --- | --- |
  | `dit.safetensors` | 1975491616 | `5872254fa9183adace11c51ddbd22999d5f9d8d6db1130e84433ced57bc571d1` |
  | `codec.safetensors` | 430582912 | `3bcfbea8c04e65259b86e80b0b8c83518964b7c0aa4c1df1f72a408db79e0a83` |
  | `dit.manifest.json` | 31800 | `96a47e3415bb955c1757bd78c0979aa211a583be66a84b6daa0b349ce6e343ae` |
  | `codec.manifest.json` | 42188 | `bcefa23841ecc6a08e1eae227f3250cbb241e8a1124c0a8414924a8a6ace9d94` |

- **Unblocked by:** an engine whose model list has these entries. It was reported to `opentranscribe`. We do not ship a
  model list of our own: the engine's list is the one that says what may be loaded.
- **Then:** in a new models folder, `./opencutroom.sh engine-models sam-audio-small` must be enough. Prove it with
  `live-separation.spec.ts`, and take the sentence about 0.8.0 out of `docs-site/docs/integrations/suite.md`.
- **Files if it is not enough:** `scripts/engine-models.sh` (`install_set`), `tests/shell/test_suite.sh`.

### 3.4 The shared engine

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
- **Left:** put the released image (3.2) in `ENGINE_IMAGE` and recreate `ot-engine`; or, once 3.4 is unblocked, join the
  shared engine instead.
- **Check:** `cutroom services` in the container lists every ability as ready, or missing with a true reason; then the
  four specs named in section 2.

### 3.6 For our release

- **No model weights:** OpenTranscribe's `check_image_model_weights.py` found none in the 0.2.1 image, deb and AppImage
  (2026-12-27). It is a step of [Releasing](../../docs-site/docs/developer-guide/releasing.md#no-model-weights), run by
  hand from its checkout: it is Python and reads its model list, so it is not copied here.
- **Also:** when the engine is published, name its image as the default of `ENGINE_IMAGE` in `scripts/suite.sh`, let
  setup pull it after asking, and take "it is never pulled" out of `docker-compose.engine.yml`, `.env.example` and the
  docs. Until then a user must build or load the image.

### 3.7 Later, small

- Let a user mark where the sound is (`SeparateRequest.sound_spans`), and choose `fast`, `balanced` or `best`.
- Try the larger SAM Audio models, and compare them by ear with the small one on real footage.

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
   `E2E_ENGINE=1` and `E2E_SEPARATION=1`: `playwright test live-engine live-separation`. Wait until step 4 shows
   separation as ready: the page asks once, when it opens.
6. `docker compose down -v`, then say over relay that the card is free.
