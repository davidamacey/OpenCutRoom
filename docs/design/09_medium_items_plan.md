# Plan: the medium items, then a release

**Status (2026-12-28):** done: released as 0.2.0. A record.

Owner, 2026-12-27: finish every small and medium item and release it; the large ones wait. Lane cards are the ones in
[`07_upstream_and_ai_media_plan.md`](07_upstream_and_ai_media_plan.md) (§5 rules, §6 cards) and, for sound, the suite's
sound generation plan §10. This page only says which agent does what, in what order.

## Wave A (parallel)

| Lane | Cards | Model | Contract owner |
| --- | --- | --- | --- |
| `sound-gen` | `gen-sound` | Opus | yes |
| `music-smooth` | `music-fit`, `smooth-motion` | Opus | no; the coordinator regenerates |
| `fcpxml` | `fcpxml-import` | Opus | no |
| `desk` | `meters`, `trim-view` | Sonnet | no |
| `curves-keys` | `keyframe-curves`, `shortcuts` | Sonnet | no |
| `styles` | `styles-page` | Sonnet | no |
| `upkeep` | open dependency pull requests, the final-join timer (`06_next_steps.md` §3), standards against the kit | Sonnet | no |

## Wave B (after `sound-gen` merges)

`sound-page`, `sound-library` and `beat-info`, with the one end-to-end spec against a fake sound service.

## Then

Live checks in the running app, the handoff, and release 0.2.0 by the steps in `06_next_steps.md` (version bump,
round, tag, image, desktop package for Linux, GitHub release, fresh install from the published release).

## Rules

- Worktree `.claude/worktrees/<lane>`, branch `lane/<lane>`; light checks only; hooks on; no push, merge or live app.
- Shared files (`app.rs`, `server.ts`, `Editor.svelte`, `Player.svelte`, `ClipInspector.svelte`, `sidebars.ts`) get
  one-line additions; the coordinator resolves them at merge and writes `CHANGELOG.md`.
- Coordinator: merge with `--no-ff`, regenerate the contract, one round on the merged tree.

Later, not in this plan: direct play, adjustment clips, compound clips, a smaller desktop package, PostgreSQL, AI masks.
