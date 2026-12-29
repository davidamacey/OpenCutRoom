# Design documents

Start with [08_handoff.md](08_handoff.md): the current position and what is left. Each plan says at its top whether it
is built.

| Document | What | State |
| --- | --- | --- |
| [00_plan.md](00_plan.md) | architecture, scope, phases, standards and owner decisions | binding |
| [01_spikes.md](01_spikes.md) | results of the phase 0 spikes and the library choices | record |
| [02_build_plan.md](02_build_plan.md) | phases 2 to 5 as lanes, the HTTP surface, corrections to the plan | built |
| [03_repo_parity_plan.md](03_repo_parity_plan.md) | commands, setup, compose overlays and docs site matched to OpenAudio and OpenSpeakers | built |
| [04_editing_cues_plan.md](04_editing_cues_plan.md) | OpenTranscribe's voice context as soft editing cues: data path, privacy, UI, assistant tool | built, except sending a recording |
| [05_release_plan.md](05_release_plan.md) | the v0.1.0 release: release scripts, installer, desktop packages, the release round and owner decisions | done; record |
| [06_next_steps.md](06_next_steps.md) | after 0.1.1: the work left then, and how to resume | older list; see 08 |
| [07_upstream_and_ai_media_plan.md](07_upstream_and_ai_media_plan.md) | upstream Scarlet features, AI media and context, and every review finding: lanes, waves and owner decisions | built, with exceptions; record |
| [08_handoff.md](08_handoff.md) | where things stand: releases, what is untried, what waits on others, what is left (start here) | current |
| [09_medium_items_plan.md](09_medium_items_plan.md) | who did the medium items, then the release | done in 0.2.0; record |
| [10_audio_engine_plan.md](10_audio_engine_plan.md) | OpenTranscribe's Rust engine as the audio backend: what works, what waits for its release, in order | client built; engine release waited for |
| [11_end_to_end_release_plan.md](11_end_to_end_release_plan.md) | release 0.3.0: what stopped a new user using the app end to end, and the order to fix it | done in 0.3.0 |
| [12_ai_masks_plan.md](12_ai_masks_plan.md) | AI masks across OpenProcessor and OpenCutRoom: find, follow, use | phase A built; B to E not built |
| [13_mask_contract.md](13_mask_contract.md) | what a mask service is asked and answers, our routes, and the mask on a clip | our side built; no service yet |
| [14_direct_play_plan.md](14_direct_play_plan.md) | direct play of an untouched clip: why it is not built, and what is built instead: preview copies on servers without a GPU | closed: not built; preview copies built |
| [15_postgresql_plan.md](15_postgresql_plan.md) | the server build's own store on PostgreSQL, the desktop on SQLite: libraries, tests on both, install, backup, move, steps | built; ships in 0.4.0 |
| [16_compound_clips_plan.md](16_compound_clips_plan.md) | several clips as one clip with a timeline of its own: the model, how it plays, edits, exports, what is refused | built; ships in 0.4.0 |
| [17_adjustment_extras_plan.md](17_adjustment_extras_plan.md) | adjustment clips that also move, crop, mask and blend what is under them: what other editors do, both render paths, what is left out | built; ships in 0.4.0 |
| [18_dictation_plan.md](18_dictation_plan.md) | speaking to the assistant: the microphone button, words while you speak, HTTPS on the home network, the desktop app's permission | button built, ships in 0.4.0; live words wait on OpenTranscribe |
| [19_desktop_and_ai_masks_plan.md](19_desktop_and_ai_masks_plan.md) | the two large features left: desktop packages for each system with the audio engine inside, and AI masks on OpenProcessor's SAM 3; phases, checks, what waits on whom | plan |
| [20_scarlet_1683_features_plan.md](20_scarlet_1683_features_plan.md) | the new features of Scarlet v0.1.1666 to v0.1.1683: what works by itself, what needs page or service work, lanes in order | lanes 1 to 4 built in 0.5.0 |
| [features/](features/) | one plan for each feature still to build from Scarlet, written for one agent to work from, each with its judgement calls | planned, not built |

Change the plan before changing direction. Where the build plan corrects the plan, the build plan wins.
