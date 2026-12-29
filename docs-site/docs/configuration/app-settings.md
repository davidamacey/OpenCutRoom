# App settings

The **Settings** page holds what can change while the app runs. It is saved in the app's own store: [the database](../operations/database.md), which is PostgreSQL in a new Docker install, or files in the data folder. Where `.env` gives a first value (addresses, keys, the local model, the films folder), what you save here wins. Keys are write-only: the page shows whether one is set, never the value.

## AI models

The assistant's providers, the default model and the agent programs found on the server. See [AI providers](../ai-providers/overview.md).

| Field | Card | What it is |
| --- | --- | --- |
| The model takes | Local model | images and audio besides text, for the [named model or the whole server](../ai-providers/overview.md#the-local-models-inputs-and-context) |
| Context (tokens) | Local model | what the server gives the model; empty is unknown |
| Compact sessions at (tokens) | Claude, Local model | 100,000 or more; empty leaves it to Claude Code |
| Compact Haiku 5.5 at 100,000 tokens | Claude | Haiku sessions only |

## Suite connections

One card per service, each with an address and a key, a **Test** button that tries what is typed without saving it, and a state: **Ready**, **Partly ready**, **Off** or **Not set up**, with [what the service can do](../integrations/suite.md#what-works-now).

| Card | Unlocks | First value in `.env` |
| --- | --- | --- |
| OpenProcessor | albums, moment search and people; finished films into the library | `CUTROOM_OPENPROCESSOR_URL`, `CUTROOM_OPENPROCESSOR_KEY` |
| Hearth | image, video and sound generation, and the search for [free music and sounds](../user-guide/music.md#free-music-and-sounds), whose keys are entered in OpenSoundRoom; the card lists the models Hearth offers, each with its licence | `CUTROOM_HEARTH_URL`, `CUTROOM_HEARTH_KEY` |
| OpenTranscribe | transcripts with word times | `CUTROOM_TRANSCRIBE_URL`, `CUTROOM_TRANSCRIBE_KEY` |
| OpenSpeakers | voices and narration; needs no key unless something in front of it asks for one | `CUTROOM_OPENSPEAKERS_URL`, `CUTROOM_OPENSPEAKERS_KEY` |

A saved key stays with its address. Saving a new address without typing the key again removes the saved key, also one that came from `.env`, so a key is never sent somewhere it was not saved for. The editing cues' token follows the same rule.

What each service does is in [suite integrations](../integrations/suite.md). The library's films project and folder (`CUTROOM_OP_PROJECT`, `CUTROOM_OP_FILMS_DIR`) and the audio engine's folders (`CUTROOM_AUDIO_SHARE_DIR`, `CUTROOM_AUDIO_ENGINE_SHARE_DIR`, `CUTROOM_AUDIO_GRPC_URL`) are settings too; their first values come from [environment variables](environment-variables.md).

## AI masks

| Field | What it is |
| --- | --- |
| Mask service address | the service that finds and follows a subject in a clip (`masks_url`, first value `CUTROOM_MASKS_URL`); it has no key |

Below the address the card says whether masks can be made now, and why not. An empty address turns them off. See [AI masks](../user-guide/masks.md).

## Editing cues

Off by default. **Show editing cues**, the OpenTranscribe backend address and service token, and **Include emotion** (off by default). See [editing cues](../user-guide/editing-cues.md).

## Exports

| Field | What it is |
| --- | --- |
| Films folder | where finished films are written (default `/data/films` in Docker) |
| Final Cut path map: on this server | a folder as this server sees it, for example the media folder |
| Final Cut path map: on the Mac | the same folder as the Mac that opens the handoff sees it |

The path map rewrites media paths in a [Final Cut handoff](../user-guide/exports.md) so Final Cut finds the files.

## Open WebUI tools

Make, list and revoke the keys of the tool server. See [Open WebUI](../integrations/open-webui.md).

## About

The version, the licence (GNU AGPL v3 or later), the notices and every third-party licence the build carries, each readable in the app, the [AI models](../about.md#ai-models) with their licences and credits, and a link to the source. The **About** link at the foot of the sidebar opens it. See [About and licences](../about.md).

## Through the API

`GET /api/settings` reads these (never the keys), and `PATCH /api/settings` changes them: a missing field is kept, and `null` or `""` clears one. A change to an address removes its key unless the same request sends it; `audio_grpc_url` counts as an address of the OpenTranscribe key. `POST /api/settings/check` tests a connection. The assistant's part is `GET /api/assistant` and `PATCH /api/assistant`: the fields above are `claude.compact_tokens`, `claude.haiku_compaction` (`default` or `price_step`), `local.context_tokens`, `local.compact_tokens`, `local.inputs` and, per model, `local.models.<id>.context_tokens` and `.inputs`; `0` or an empty list removes one. See the [API reference](../api-reference/overview.md).
