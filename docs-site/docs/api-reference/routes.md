# Routes

The routes of `/auth`, `/healthz` and `/api`, from `crates/cutroom-server/openapi.json`. The running app serves the same document, with every request and answer schema, at `/openapi.json`. Every `/api` route needs the session cookie ([overview](overview.md)).

## Sign-in

| Route | What |
| --- | --- |
| `POST /auth/login` | Signs in with the password. 429 while another attempt from the same address is being checked. |
| `POST /auth/logout` | Signs out: ends this session. Through the home gate with `CUTROOM_GATE_LOGOUT_URL` set, answers 200 with the gate's sign-out page to go on to. |
| `GET /auth/session` | Whether this browser is signed in, and how to sign in. |

## Status

| Route | What |
| --- | --- |
| `GET /api/status` | Engine, assistant host and what each suite service can do. A service is asked at most once a minute, for at most five seconds. |
| `GET /healthz` | 200 when the engine is ready, else 503. |

`GET /licenses/<file>` serves the licence files as plain text without a session; it is a static folder, not part of the OpenAPI document ([About and licences](../about.md)).

## Settings

| Route | What |
| --- | --- |
| `GET /api/settings` | The settings, without keys. |
| `PATCH /api/settings` | Changes settings: a missing field is kept, `null` or `""` clears it. |
| `POST /api/settings/check` | Tests a suite connection with the typed values, or what is saved, as `/api/status` checks it. Nothing is saved. |

## Assistant

| Route | What |
| --- | --- |
| `GET /api/assistant` | The assistant's models, keys (whether set, never the value), programs and default model. |
| `PATCH /api/assistant` | Changes the assistant's settings: `""` removes a key, `null` clears the owner's pick. The host restarts. |
| `POST /api/assistant/check` | Tests one provider with the typed values, or what is saved. Nothing is saved. |
| `POST /api/assistant/claude-login` | Claude sign-in: start, send the code, cancel, or sign out. Answers the sign-in as it is now (`null` after a sign-out). |

## Jobs

| Route | What |
| --- | --- |
| `GET /api/jobs` | Lists jobs, newest first. |
| `GET /api/jobs/{id}` | One job. |
| `POST /api/jobs/{id}/cancel` | Asks a job to stop; it ends `cancelled` shortly after. |

## Files

| Route | What |
| --- | --- |
| `GET /api/files` | One page of a folder under the media roots: folders first, then by name; no dotfiles. |

## Generation

| Route | What |
| --- | --- |
| `GET /api/gen/models` | The image, video and sound models Hearth offers; each with its `licence` when Hearth states one, and a sound model with its `limits`. |
| `POST /api/projects/{pid}/gen/image` | Generates a picture into the project; starts a job. |
| `POST /api/projects/{pid}/gen/video` | Generates a video into the project, for example to fill a gap; starts a job. |
| `POST /api/projects/{pid}/gen/sound` | Makes music or a sound effect (`sound`: `music` or `sound_effect`) and adds it to the project's media; with `at` or `gap` it is also proposed for review, with `clip_id` it becomes a take of that sound clip. `count` makes up to four versions to choose from. Starts a job whose result is a `SoundResult`. |
| `POST /api/projects/{pid}/gen/sound/place` | Proposes a sound of the project's media at a time or in a gap, as a change to review. Answers `409` while the editor still reads the file. |
| `GET /api/projects/{pid}/takes` | The project's generated takes, newest first; `clip` narrows to one clip. |
| `POST /api/projects/{pid}/takes/{take}/use` | Uses a take in the project. |

## Free sounds

| Route | What |
| --- | --- |
| `GET /api/sounds` | Whether free sounds can be searched for and added, or the reason why not. Sends nothing to a library. |
| `GET /api/sounds/search` | Searches Openverse or Freesound (`source`) for music or a sound effect (`sound`); the words (`q`) are sent to that library. Each result has its licence, its `credit` line, and `unusable` when it cannot be added. Answers `409` with the reason when the library is not set up, `429` when it takes no more searches for now. |
| `GET /api/sounds/preview` | Plays a result's `preview_url` (`url`), whole or by `Range`; only the libraries' own file servers are asked. |
| `POST /api/projects/{pid}/sounds` | Adds one result to the project's media with its licence and credit line; with `at` it is also proposed for review. Starts a job whose result is an `AddedSound`. |

## Editing cues

| Route | What |
| --- | --- |
| `GET /api/projects/{pid}/media/{mid}/cues` | A media item's editing cues: hints with scores from audio models, never instructions. |
| `PUT /api/projects/{pid}/media/{mid}/cues/link` | Links the OpenTranscribe file that holds this media item's voice context. |
| `DELETE /api/projects/{pid}/media/{mid}/cues/link` | Forgets the link; the file stays in OpenTranscribe. |
| `GET /api/projects/{pid}/sound-facts` | What the recordings sound like, as measured by the audio engine; starts a job for what is not heard yet. |
| `GET /api/projects/{pid}/reel-check` | Measures the newest timeline, or a mix's (`mix=`), as a finished cut: beats, gaps, repeats, near copies, words and laughs cut, loud or noisy footage, length against `target_s=`, short shots; `music=` names the music. Reads only. |

## Sound and narration

Each route that starts work answers `202` with the job. See [narration and sound clean-up](../user-guide/narration.md).

| Route | What |
| --- | --- |
| `GET /api/voice/capabilities` | Which of clean, separate and narrate can run now, and why not. |
| `GET /api/voice/voices` | One page of the voices that can speak now, by model and voice, each with its model's `licence`. |
| `POST /api/voice/previews` | Speaks a short text to hear a voice; starts a job. |
| `GET /api/voice/previews/{id}` | A preview's audio. |
| `POST /api/projects/{pid}/audio/clean` | Takes the noise out of a clip's sound; starts a job. |
| `POST /api/projects/{pid}/audio/separate` | Keeps or takes out one described sound of a clip; takes `preset` (`fast`, `balanced`, `best`) and `seed` to repeat a run; the job's result has the `seed` that ran. Starts a job. |
| `POST /api/projects/{pid}/audio/narrate` | Speaks a text onto the timeline; starts a job. |
| `POST /api/projects/{pid}/audio/fit` | Cuts whole bars out of a song so that it ends with the picture, or lasts `target_s`; takes the song's `clip_id`, or a `media_id` to place. Proposes the change; starts a job. |
| `POST /api/projects/{pid}/smooth-motion` | Draws the pictures a slowed video clip lacks and proposes the swap, at most 60 seconds as it plays; starts a job. |

## AI masks

These need a mask service of your own, at the address set in Settings or `CUTROOM_MASKS_URL` (see [environment variables](../configuration/environment-variables.md)); none ships with OpenCutRoom. Without an address `GET /api/masks` answers `ready: false` with the reason, and the other two answer `409` with the same sentence. A service that does not answer gives `502`.

Times are whole microseconds from the start of the video file, and a time means the frame shown then.

| Route | What |
| --- | --- |
| `GET /api/masks` | Whether AI masks can be made now, why not, and what the mask service can do. |
| `POST /api/projects/{pid}/masks/find` | Finds up to four subjects in one frame of a video from clicks, a box or words, and answers their masks at once, with that frame's own time. Changes nothing. A busy service gives `429` with `Retry-After`. |
| `POST /api/projects/{pid}/masks/follow` | Follows the subjects through a clip, at most 60 seconds of its file (the clip as it plays, with what its transitions show, unless `start_us` and `end_us` are given), and proposes the mask on it; starts a job. The mask video goes to a **Masks** folder in the media bin, and how the clip's mask edge was set (`invert`, `feather`, `grow`) stays. Two marks on one frame of the file count as one with the clicks of both. |

## Library (OpenProcessor)

| Route | What |
| --- | --- |
| `GET /api/op/links` | Where an OpenProcessor item (`asset`) was pulled into projects. |
| `GET /api/op/moments` | Library search by words, people, place, dates, favourites, quality or kind of object; a video that matched carries the span. |
| `GET /api/op/moments/sheet` | One contact sheet of the first twelve results of the same search, from the library's thumbnails and storyboards, with each cell's label. What must be blurred is named, not drawn. |
| `GET /api/op/music` | The library's music: tempo, mood, licence and the credit line it asks for. With `memory_id`, that memory's suggested track comes first. Paged. |
| `GET /api/op/people` | People somebody has named in the library. |
| `GET /api/op/projects` | The libraries the key may read. |
| `GET /api/op/projects/{id}/albums` | A library's albums. |
| `GET /api/op/projects/{id}/items` | An album's photos and videos, or every video when no album is named. |
| `GET /api/op/projects/{id}/items/{image_id}` | One photo or video of a library. |
| `GET /api/op/projects/{id}/memories` | A library's memories. |
| `GET /api/op/projects/{id}/thumbnails/{image_id}` | The thumbnail needs the key, so the browser gets it through cutroom. |
| `GET /api/op/understand` | Reads a sentence as the words and filters the library search takes. |
| `POST /api/op/memories/from_prompt` | Asks the library for a memory of the editor's sentence, with the write key; starts a job that answers with the memory's id. |
| `POST /api/projects/{pid}/library/send` | Sends footage of a project to the library, with the write key; starts a job that says what is analysed and what is waiting. |
| `GET /api/projects/{pid}/media-facts` | What is known about the project's media: caption, confirmed people, place, date, best span, objects, sharpness, rating. The first read starts a job that fills in what is missing. |
| `PUT /api/projects/{pid}/media/{mid}/marks` | Sets the rating (0 to 5) and keywords of a media item. |
| `POST /api/projects/{pid}/music` | Copies one track of the library's music into the project, with its licence; starts a job. |
| `POST /api/projects/{pid}/pull` | Copies the picked library items into the project; starts a job. |
| `GET /api/projects/{pid}/overview` | Contact sheets of the project's media, two or three frames a video, as base64 JPEG with each cell's label; `media=`, `sheets=` (1 to 10) and `cursor=`. 429 while other sheets are being made. |
| `GET /api/projects/{pid}/shots` | The spans worth using, best first, with the score, the reasons, people, objects and words; near copies give one. Names the videos without an analysis. |

## Scopes

| Route | What |
| --- | --- |
| `GET /api/projects/{pid}/scopes` | One [scope](../user-guide/colour.md#scopes) (`kind`: `waveform`, `parade`, `vectorscope` or `histogram`) of the finished picture at `t` seconds of the timeline `version`, as a PNG. Changes nothing. |

## Exports

| Route | What |
| --- | --- |
| `POST /api/projects/{pid}/exports/film` | Renders a film of each mix named (1 to 20) into the films folder, and adds it to the library when asked; starts a job a mix. |
| `POST /api/projects/{pid}/exports/handoff` | Writes a Final Cut handoff folder; starts a job. |

## Open WebUI tool keys

| Route | What |
| --- | --- |
| `GET /api/tools/keys` | The tool keys: name, scope, last four characters, last use. |
| `POST /api/tools/keys` | Makes a tool key; the answer shows it this once. |
| `DELETE /api/tools/keys/{id}` | Revokes a tool key at once. |

## Not in this document

- `/engine/*` and `/engine/ws`: the editing engine's own API, passed through after the session check.
- `/tools/*`: the Open WebUI tool server, with its own document at `/tools/openapi.json`; see [Open WebUI](../integrations/open-webui.md).
