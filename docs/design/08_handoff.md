# Handoff: what is left after the fourth wave

State on 2026-12-27, written so a fresh session can pick up any item alone. Read the root `CLAUDE.md`, then this page.
Lane cards are in [`07_upstream_and_ai_media_plan.md`](07_upstream_and_ai_media_plan.md); older open items are still
in [`06_next_steps.md`](06_next_steps.md). Do the sections in order.

## Done

- Waves 0 to 4 of plan 07 are merged and passed the release round (precommit, frontend, docs, images, stack, e2e,
  fresh install). Not released: the last release is 0.1.1.
- Engine: Scarlet v0.1.1666 with patches `0001` to `0016` (`opencutroom/fixes-v0.1.1666` in the Scarlet checkout).
- A new engine migrates the library's database. Back up before updating an install: `./opencutroom.sh backup`.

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

### 1.2 Limits by design

- A run of the "Make a video" box resumes only in the same browser.
- Saved grade stills are kept in the browser.
- A change you ask the assistant for is made at once; **Reject** takes it back. Only its suggestions wait for approval.
- A further cut next to a kept one is listed in the same **Review** card, which still reads **Kept**. This is how the
  engine groups neighbouring cuts; what **Reject** takes back on such a card has not been checked.

## 2. Tried against the real thing

On 2026-12-27, against the running web app:

- **The assistant** (a cloud model, by API key): a requested cut, then **Keep**, and a cut, then **Reject**
  (`frontend/e2e/live-assistant.spec.ts`).
- **Hearth**: a picture generated into a new project (`frontend/e2e/live-hearth.spec.ts`).
- **The new screens** at 1440x900: media bin, colour, export, settings, editor. On a phone only the projects page.

This found and fixed five faults: a mounted Claude Code was not found; **Keep** seemed to do nothing; an empty project
could not generate; a saved default model showed as blank; two media filters were cut off.

Still to try. Each needs a running service and, where it sends footage to a model, the owner's test key.

| Check | How | Pass |
| --- | --- | --- |
| OpenProcessor library | create an API key in OpenProcessor, set it in Settings; pull an album, ask for an overview, add reel music | facts and sheets appear; unconfirmed names do not |
| Draft from a sentence, send footage | with the write key and `CUTROOM_OP_FILMS_DIR` | one memory; the sent files are analysed |
| OpenTranscribe audio engine | start the shared engine, then `scripts/test/suite_live.sh` | words with times and speakers; missing features say why |
| Sound facts | same engine | laughter and pauses listed; clean-up and loudness wait for the engine's release |
| A local model | choose one in Settings | the context limit is passed; answers are capped |
| Last-frame gap fill | needs Hearth to offer capability `last-frame` | off until then |
| Cameras, titles, scopes and the make box by eye | with two cameras of one event | usable at 1440x900 and on a phone |
| Desktop packages | `scripts/build_desktop.sh`, `scripts/build_desktop.ps1` | each installer driven on its own OS |

## 3. Features left (all optional), in order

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
| Playback of speech, music and sounds in Hearth's chat | fixed and deployed 2026-12-27; speech checked in a browser, the sound tool by unit tests only | ask for a sound in a chat and play it |
| Cloned voices read aloud | likely broken (from the code, untried) | lane H8 |
| OpenSpeakers sign-in (security), job links, drafts | built on `lane/speech`, not merged; on hold by the owner | when taken up, give Hearth and OpenCutRoom the token first |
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
