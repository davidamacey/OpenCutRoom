# Release 0.3.0: a new user can use the app end to end

**Status (2026-12-28):** done: 0.3.0 was released with the transcriber built into the image. Still open: the items of §3a and §4 that wait on OpenTranscribe.

State on 2026-12-28, for a fresh agent. Read the root `CLAUDE.md` and [`08_handoff.md`](08_handoff.md) first. The
audio engine detail stays in [`10_audio_engine_plan.md`](10_audio_engine_plan.md).

**Owner, 2026-12-28:** whisper.cpp in the image is the default for now. The OpenTranscribe engine stays the suite's own
engine: keep all the code that sets it up and uses it, and test it with each change to transcription. It becomes the
recommended path once it is vetted on Linux, macOS and Windows. Engines are to be shared later, so that apps on one
computer do not each load a model onto the card.

**Goal:** someone with a Linux computer and none of the owner's other apps installs OpenCutRoom, adds footage, gets a
transcript, asks for an edit, reviews it and exports a film.

## 1. Where it stands

- Public already: the repository, the docs site, the 0.2.1 release, the image `davidamacey/opencutroom:0.2.1` and the
  one-line installer.
- `main` is 12 commits past `v0.2.1` (audio engine contract 1.23, separation model setup); CI is green.
- `scripts/test/fresh_install.sh` proves install, sign-in, backup and restore. It does not add footage, transcribe,
  ask the assistant or export, so the goal above has never been tested on a clean install.

## 2. Blocks a new user

| # | Gap | Evidence | Fix |
| --- | --- | --- | --- |
| B1 | The web image cannot transcribe, so cutting by transcript and captions from speech do not work without the audio engine | `docs-site/docs/integrations/suite.md`; no whisper in `Dockerfile`; `scripts/build_desktop.sh` builds `whisper-cli` for desktop only | build `whisper-cli` (CPU) into the image with Scarlet's `build-whisper.mjs`, as the desktop build does; the model is downloaded at run time, never put in the image |
| B2 | The audio engine cannot be got by a user | setup pulls none (`.env.example`); Docker Hub holds only `opentranscribe-engine:dev-abc1234-cuda-amd64`; OpenTranscribe's `next/audio-engine` is not merged into its release branch | waits on OpenTranscribe (section 4). Not needed for 0.3.0 once B1 is done |
| B3 | The assistant needs Claude Code installed on the host, which the README's install steps do not say | `README.md` "Install" and "First start"; `check_claude` in `setup-opencutroom.sh` | say it under Requirements and First start; make Settings say what is missing and how to add it (check first what it says today) |
| B4 | The docs promise transcripts without any other app | `docs-site/docs/faq.md`, `docs-site/docs/installation/requirements.md` | true after B1; correct them in the same change |

**Owner, 2026-12-28, how the engine ships:** the desktop app carries the Rust engine inside its bundle for each system;
the Docker version runs transcription and audio work in a container of the engine. The desktop bundling is later work
(it needs the engine proven on Linux, macOS and Windows); until then the desktop build keeps whisper.cpp.

**Owner, 2026-12-28, releases:** 0.3.0 ships the Docker image alone. Do not build or wait for desktop packages; they
are taken up later, on their own machines.

## 3. Work, in order

1. **B1.** A test seen to fail first: a clean image transcribes a short clip with no engine configured. A second one:
   with the engine set up, the words still come from the engine. Then the
   Dockerfile stage, the licence listing (`NOTICE`, `scripts/licenses/third_party.sh`, the image gate) and the docs.
   Read Scarlet's `docs/transcription-models.md` for the model download and its first-use prompt before writing any code.
2. **End-to-end test on a clean install.** Extend `scripts/test/fresh_install.sh`, or add a browser spec it runs:
   sign in, create a project, add a clip, transcribe, cut words by transcript, export, check the file. The assistant
   step runs when a key is given. This is the gate for the release.
3. **B3, B4** and README screenshots (there are none).
4. **Separation seed** (plan 10, "News"). Small; only matters with the engine.
5. **Release 0.3.0** with the `release-round` skill: bump `VERSION` and `CHANGELOG.md`, run the full round, tag,
   publish the image (no desktop packages), then run the published one-liner on a clean folder.
6. Move the owner's live app from `0.2.1-g81a431ab92c4` to the released image.

## 3a. Before the Rust engine is offered to users as the upgrade

Found by reading the code on 2026-12-28; none holds back 0.3.0.

| Item | Now | To do |
| --- | --- | --- |
| Transcripts made before the engine was turned on | done: **Transcribe again**; checked on a clean install (built-in transcript, then the engine's) | none |
| Sound events | done: laughter is heard in its place (`live-engine.spec.ts`, `fixtures/crowd.m4a`). Applause is scored but never named: the engine names only sounds whose threshold it has measured (OpenTranscribe, 2026-12-28) | theirs: why the applause was no loud sound |
| Finding a described sound | not available in a job in this engine, whatever is installed; being added on their side | when their release candidate has it: install `pe-a-frame-small` by default or on request, and test `sounds=applause` |
| The engine stops after it was in use | the editing engine stays pointed at it, so a new transcription fails; whisper.cpp does not take over | kept (no silent drop in quality); the task already says the engine did not answer, and the user page says so (2026-12-28) |
| Switching the engine off | done: `start` and `stop` remove its container | none |

The engine reaches users as a published container image, not as code: this repository copies only its contract
(`crates/cutroom-suite/proto`). Its detail goes to the assistant (`sound_facts`, `cues_get`); no page shows it.

## 4. Waits on others

| Item | Waits on | Then |
| --- | --- | --- |
| Release-candidate engine image (contract 1.23, SAM Audio checksums) | OpenTranscribe's test and speed runs, 2026-12-28 | plan 10 §3.2 and §3.3: live specs, separation with no hand step |
| Published engine image and its source | OpenTranscribe v0.7.0, which its owner publishes: `davidamacey/opentranscribe-engine` (RTX 30 and 40), with `-rtx40`, `-rtx50`, `-sm90`, `-sm75` and `-lite` for other hardware | plan 10 §3.6: default `ENGINE_IMAGE` once it is public, setup pulls it after asking; a later release of ours |
| Shared engine | their `--with-engine-share opencutroom` (from a checkout): secret in `<checkout>/secrets/ot_engine_client_opencutroom`, recordings read from `ENGINE_SHARE_OPENCUTROOM_DIR` (default `../OpenCutRoom/audio-share`), network `ot-engine-shared`. Matches `setup --audio-engine shared` as written; not tried | plan 10 §3.4 |

## 5. Owner

- Desktop packages have not been installed and driven on their own systems (`docs/release/desktop_checklist.md`).
  Later work, with the bundles.

## 6. Not in 0.3.0

The large items of [`08_handoff.md`](08_handoff.md) §3, OpenSpeakers sign-in, and the untried checks of its §2 other
than what step 2 covers (local model, draft from a sentence, last-frame gap fill, real FCPXML).

## 7. Standards

Rules `docker.md` (B1: pinned sources, non-root, image gate with Trivy), `shell.md` (tests in step 2) and `svelte.md`
(B3) apply, checked by the commit hooks and `scripts/test/round.sh`. No new server route or store is expected.
