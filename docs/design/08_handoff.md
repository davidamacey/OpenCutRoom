# Handoff: what is left after the fourth wave

State on 2026-12-27, written so a fresh session can pick up any item alone. Read the root `CLAUDE.md`, then this page.
Lane cards are in [`07_upstream_and_ai_media_plan.md`](07_upstream_and_ai_media_plan.md); older open items are still
in [`06_next_steps.md`](06_next_steps.md). Do the sections in order.

## Done

- Waves 0 to 4 of plan 07 are merged and passed the release round (precommit, frontend, docs, images, stack, e2e,
  fresh install). Not released: the last release is 0.1.1.
- Engine: Scarlet v0.1.1666 with patches `0001` to `0016` (`opencutroom/fixes-v0.1.1666` in the Scarlet checkout).
- A new engine migrates the library's database. Back up before updating an install: `./opencutroom.sh backup`.

## 1. Known bugs, not yet fixed

Each fix starts with a test seen to fail.

### 1.1 Pictures that should be blurred (privacy, do first)

- **What:** `cutroom` leaves a picture with a blur box out of its own contact sheets
  (`crates/cutroom-suite/src/op/pictures.rs`, `crates/cutroom-suite/src/overview.rs`). The engine's own frame tools
  know nothing of the boxes, so the assistant can still see a pulled original through them.
- **Where:** `GET /projects/:id/versions/:version/frame` (`apps/server/src/routes/renders.ts`), `contact-sheet` and
  `timeline-pictures` (`routes/inspection.ts`), the frame tool in `packages/mcp/src/inspection-tools.ts`. List any other
  route that returns pixels before fixing.
- **Choose first:** blur at pull time (the model and the film both get the blurred file) or keep the boxes beside the
  media and apply them in an engine patch for model-facing pictures only. Ask the owner which: the first also blurs the
  finished film.
- **Done when:** a test pulls an item with a box and no route or tool a model can call returns it unblurred.
- **Until then:** the privacy promise holds for `cutroom`'s own tools only. `docs-site/docs/integrations/suite.md` says so.

### 1.2 Limits by design (features if wanted, not bugs)

- A run of the "Make a video" box resumes only in the same browser.
- Saved grade stills are kept in the browser.

Fixed on 2026-12-27: a camera switch keeps the camera's grade, a restart no longer repeats a library draft, the engine's
context note matches Claude Code 2.1.323 (the app itself guesses no size), and the engine's remux test passes with
FFmpeg 9.1.

## 2. Not yet tried against the real thing

Each needs a running service and, where it sends footage to a model, the owner's test key. Record the result here.

| Check | How | Pass |
| --- | --- | --- |
| OpenProcessor library | set it up in Settings; pull an album, ask for an overview, add reel music | facts and sheets appear; unconfirmed names do not |
| Draft from a sentence, send footage | with the write key and `CUTROOM_OP_FILMS_DIR` | one memory; the sent files are analysed |
| OpenTranscribe audio engine | `scripts/test/suite_live.sh` | words with times and speakers; missing features say why |
| Sound facts | same engine | laughter and pauses listed; clean-up and loudness wait for the engine's release |
| A local model | choose one in Settings | the context limit is passed; answers are capped |
| Last-frame gap fill | needs Hearth to offer capability `last-frame` | off until then |
| The new panels by eye | open media bin, colour, cameras, titles, scopes, export, make box | usable at 1440x900 and on a phone |
| Desktop packages | `scripts/build_desktop.sh`, `scripts/build_desktop.ps1` | each installer driven on its own OS |

## 3. Features left, in order

1. **Sound in the editor** (lane cards in the suite's sound generation plan, section 10): `gen-sound` (generation kind
   and Hearth client in `crates/cutroom-gen`, tools `generate_music` and `generate_sound_effect`), `sound-page`,
   `sound-library`, `beat-info`, one end-to-end test with a fake sound service. The service exists: Hearth's
   `/v1/sound`.
2. **PostgreSQL for the server build; desktop keeps SQLite** (suite shared platform plan, section 7.1): plan and docs
   change first, then the store behind a feature with one contract test suite run on both, then compose overlay, setup,
   data move, backup and restore. Stores today: `crates/cutroom-core/src/store/` and `crates/cutroom-tools/src/store.rs`.
3. **Waves 5 to 8** of plan 07: editing desk; engine clips, import and desktop; nested timelines and slow motion; AI
   masks (the owner must accept the mask model's licence).
4. **Finish:** whole-code audit, fresh install, docs, version bump, release as in `06_next_steps.md`.

## 4. Elsewhere in the suite

These live in their own repos, with their own plans (media generation and shared platform plans in `open-suite`).

| Item | State | Next |
| --- | --- | --- |
| Speech playback fix in Hearth's chat (a bug fix) | built and tested on a throwaway stack, not deployed | merge the two `lane/audio-player` branches, back up the chat database, rebuild, confirm a file plays |
| Cloned voices read aloud | likely broken (from the code, untried) | lane H8 |
| OpenSpeakers sign-in (security), job links, drafts | built on `lane/speech`, not merged; integration and fresh-install tests not run | give Hearth and OpenCutRoom the token first |
| Shared PostgreSQL server, backups | built in OpenSuite; no app joined | choose a backup disk, then the OpenSoundRoom pilot |
| Music and sound settings page, create page, sharing | planned | media generation plan |

## How to work a wave

1. One seam commit, one worktree per lane under `.claude/worktrees/`, one owner of the API contract.
2. Merge with `--no-ff`. Never put a time limit on `git merge` or `git commit`.
3. Regenerate the contract: run `cargo test -p cutroom-server the_committed_openapi_contract_is_current` twice, then
   `npm run gen:api` in `frontend/`. Run `engine/prepare.sh` if patches changed.
4. Lanes may share one Cargo target; `touch crates/*/src/*.rs` before testing the merged tree.
5. `scripts/test/round.sh --expect-head <sha>`. Push only a commit that passed every tier.
6. Tests that run a fake program write it with `cutroom_core::fixtures::write_program`.
7. A new frontend page test must answer every request the page makes, or it fails when the page grows.
