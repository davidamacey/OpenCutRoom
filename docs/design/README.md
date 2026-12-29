# Design documents

| Document | What | State |
| --- | --- | --- |
| [00_plan.md](00_plan.md) | architecture, scope, phases, standards and owner decisions | binding |
| [01_spikes.md](01_spikes.md) | results of the phase 0 spikes and the library choices | record |
| [02_build_plan.md](02_build_plan.md) | phases 2 to 5 as lanes, the HTTP surface, corrections to the plan | current |
| [03_repo_parity_plan.md](03_repo_parity_plan.md) | commands, setup, compose overlays and docs site matched to OpenAudio and OpenSpeakers | current |
| [04_editing_cues_plan.md](04_editing_cues_plan.md) | OpenTranscribe's voice context as soft editing cues: data path, privacy, UI, assistant tool | current |
| [05_release_plan.md](05_release_plan.md) | the v0.1.0 release: release scripts, installer, desktop packages, the release round and owner decisions | record |
| [06_next_steps.md](06_next_steps.md) | after 0.1.1: the work left, in order, and how to resume | current |
| [08_handoff.md](08_handoff.md) | after wave 4: known bugs, what is untried, features left (start here) | current |
| [11_end_to_end_release_plan.md](11_end_to_end_release_plan.md) | release 0.3.0: what stops a new user using the app end to end, and the order to fix it | current |
| [12_ai_masks_plan.md](12_ai_masks_plan.md) | AI masks across OpenProcessor and OpenCutRoom: find, follow, use | planned |
| [13_mask_contract.md](13_mask_contract.md) | what a mask service is asked and answers, our routes, and the mask on a clip | current |
| [09_medium_items_plan.md](09_medium_items_plan.md) | who does the medium items, then the release | current |
| [10_audio_engine_plan.md](10_audio_engine_plan.md) | OpenTranscribe's Rust engine as the audio backend: what works, what waits for its release, in order | current |
| [14_direct_play_plan.md](14_direct_play_plan.md) | direct play of an untouched clip: why it is not built, and what is built instead: preview copies on servers without a GPU | closed 2026-12-28: not built; preview copies built |
| [15_postgresql_plan.md](15_postgresql_plan.md) | the server build's own store on PostgreSQL, the desktop on SQLite: libraries, tests on both, install, backup, move, steps | approved; built (all 4 steps), ships after 0.3.0 |
| [16_compound_clips_plan.md](16_compound_clips_plan.md) | several clips as one clip with a timeline of its own: the model, how it plays, edits, exports, what is refused | built 2026-12-28 |
| [17_adjustment_extras_plan.md](17_adjustment_extras_plan.md) | adjustment clips that also move, crop, mask and blend what is under them: what other editors do, both render paths, what is left out | built; engine patch to export |
| [07_upstream_and_ai_media_plan.md](07_upstream_and_ai_media_plan.md) | upstream Scarlet features, AI media and context, and every review finding: lanes, waves and owner decisions | current |

Change the plan before changing direction. Where the build plan corrects the plan, the build plan wins.
