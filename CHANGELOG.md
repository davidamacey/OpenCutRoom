# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `CUTROOM_DB_DIR` keeps the PostgreSQL data in a folder of your choice, for example on a fast disk. Empty: the
  Docker volume, as before.

## [0.5.0] - 2026-12-29

### Added

- 360° footage: ask the assistant to look around a stitched 360° video and it turns the recording into an ordinary
  picture, aimed, widened and moved over time as you ask. An AI mask turns with the view, and slipping the clip or
  speeding up a compound clip around it keeps the view on what it was aimed at. A trip to Final Cut and back keeps it.
- Set a 360° video's view by hand in the inspector: turn, tilt and field of view, with keyframes. 360° files are marked
  in the media list.
- Send (or Enter) while you dictate ends the recording and sends your words with what you had typed. The message stays
  in the box if the words cannot be read or something changed meanwhile.
- The Styles page lists what a study learned, with how many videos show each rule, and says when the videos changed
  since the draft; save it once it has been studied again.

### Changed

- The editing engine is Scarlet v0.1.1683 (was v0.1.1666), with OpenCutRoom's 26 patches moved onto it and a 27th for
  360° views. **It updates the library's database when it first starts: run `./opencutroom.sh backup` before updating.**
- From the new engine: a file that is in another of your projects gets its preview copy, faces, text, cuts and speakers
  from there instead of being read again; a style study compares finished videos and transcribes one without captions; a
  colour correction limited to a range draws faster; and a preview is ready sooner after a small change to its sound.

### Security

- The new engine can make pictures with other providers' tools (a signed-in Codex, Gemini and others), which would send
  prompts and reference pictures to them. OpenCutRoom switches that off; pictures come from Hearth only.

### Fixed

- Files in a hand-off or export whose names are long or nearly the same no longer collide, and a Premiere file keeps
  drop-frame timecode for a recording that starts at zero.
- A dictation of noise with no words no longer puts a stray word or a full stop in the message box.

## [0.4.1] - 2026-12-29

### Fixed

- With the app also on another stack's network (the suite, a photo library), `database move` and a PostgreSQL install
  could reach that stack's database, which also answers to `postgres`, and fail to sign in. The app now asks for its own
  database by its container's name. Nothing was moved or changed when this happened.
- Asked for an adjustment clip, the assistant could instead copy the footage onto a new track and put the look on the
  copy. It is now told that a copy is not an adjustment clip.

## [0.4.0] - 2026-12-29

### Added

- Compound clips: make the selected clips into one clip that plays as they did, then move, trim, retime, grade, mask or
  fade it as one. Double-click it to open and edit the inside, up to three deep; every clip that plays it follows. **Take
  apart** gives the clips back. The transcript finds the words inside, and the assistant can make and edit them too. EDL,
  OTIO and the Final Cut handoff get the clips inside, and list what that leaves out.
- Adjustment clips: a clip with colour and effects but no picture, drawn over every track under it for as long as it
  lasts, with a strength that can be keyed. **Adjustment** in the timeline's toolbar adds one over the marked range, the
  selected clips or the next few seconds, and the assistant can add them too. The preview shows it. Final Cut, Premiere,
  OTIO and EDL files can't hold one: they leave it out and say so, and an import lays it back.
- On a server without a GPU, the engine makes small preview copies of videos taller than the preview in the background,
  so large footage previews faster there. One at a time, at the lowest priority; `SCARLET_SOFTWARE_PROXIES=0` in `.env`
  turns it off.
- AI masks: click a subject in a video clip, have it followed through the clip, and show the subject alone or limit the
  clip's picture effects to it. The mask comes as a change to review, with its video in a **Masks** folder of the media
  bin. Finding and following need a separate mask service, set by its address (Settings, or `CUTROOM_MASKS_URL`); none
  ships yet, so without one the feature is off and says so.
- PostgreSQL for a new Docker install: the app's own data (settings, keys, sessions, jobs, takes) is in a `postgres`
  container on an internal network, with a password that setup makes. `./setup-opencutroom.sh --database sqlite` keeps
  SQLite, and an install that updates stays on SQLite. `docker-compose.suite-db.yml` uses the suite's shared server
  instead.
- `./opencutroom.sh database move` moves an install from SQLite to PostgreSQL, and `database undo-move` goes back.
  `backup` and `restore` take the database with the data folder. A database that already holds data is refused before
  the app is stopped, a move that was killed is finished (and the app started) by running it again, and while a killed
  command's container still works, the script says so instead of working beside it. `health` also asks the database.
- Backups leave out the downloaded models (about 1 GB), so the app is stopped for much less time; a restore keeps the
  ones the install has. Ctrl-C during a backup or restore now ends the container that does the work.
- Adjustment clips can move, crop, mask and blend what is under them. **Position and crop** place all the tracks below as
  one picture, with keyframes for a push in over several shots; **Mask** limits the clip to a line, circle or rectangle
  that can move; **Blend** mixes the changed picture with the unchanged one. The assistant can set them too. Chroma key,
  steadying and AI masks stay with the recording they read.
- `/spoken-cues`: edits a recording by what was said on it for the editor ("action", "cut", "scratch that", "that was
  the good one", notes to the editor). Words on a recording only decide the cut; anything else becomes a to-do marker.
  `/script-cut` and the dialogue pass use it when asked.
- Dictation: speak to the assistant instead of typing. Press the microphone beside **Send**, or hold **Alt+V**, and the
  words are written into the message box to read over; nothing is sent by itself. It is also in **Revise**, **Make a
  video** and style studies. Your own server writes it down with the transcriber it uses for footage, and deletes the
  recording. Browsers give the microphone only to a page opened over HTTPS or on the same computer; elsewhere the button
  says so and what to do.
- HTTPS on the same port as plain HTTP, off by default: list the names you open the app on in `CUTROOM_HTTPS_NAMES` and
  the app makes a certificate, or give your own (`CUTROOM_HTTPS_CERT_FILE`, `CUTROOM_HTTPS_KEY_FILE`). A browser on
  another computer needs it for dictation.
- The desktop app may use the microphone, for dictation.
- The Export page has a **Loudness** tick that levels the open mix to -14 LUFS with a true peak limit, or takes the target off to export the sound untouched. `/family-film` now sets the same target.

### Fixed

- Play after moving the playhead, or moving it during playback, could play the old place, picture and sound, until the
  new stretch was rendered. The player now goes there at once and says it is rendering.
- Jumping while paused (the transport buttons, a timecode) left the timeline where it was, with the playhead out of
  sight. The view now turns to it.
- With **Include emotion** on, the audio engine's scales (`valence`, `arousal`) were listed as emotions, nearly always
  with the highest score. Only angry, happy and sad are emotions now. Files heard before keep what was stored until the
  engine or its models change.
- A recording with more noise than voice read `voice +-10 dB` in the assistant's summary; it reads `voice -10 dB`.
- After a newer engine, `engine-models` with no name now also prepares what was installed before, such as a separation
  model, instead of leaving it off.
- Installing a model for our own engine could warn that the engine would not serve it, although it does.
- With more tracks than fit, scrolling the timeline moved the lanes without their headers, so that a header sat beside
  another track. The two now scroll together.
- The clip menu could run off the bottom of the window. It now stays inside it.
- A colour clip whose opacity moves over it could show the wrong strength in part of the video, because the engine reused
  one rendered stretch for another.
- Tool keys: after the newest key was revoked, the next key made could be given an answer kept for the old one, if it
  repeated a request id. Revoking a key now removes its answers, and no key takes the place of an older one.
- A tool call whose client disconnected at the wrong moment could be started a second time when it was repeated.
- Two changes of the settings at the same moment could leave a saved key beside the address of the other change.
- Text with a zero character (some captions and error messages have one) is kept without it; an id with one is refused.
- A compound clip shows the waveform of what is heard inside it. It played its sound but showed none.
- At phone width the timeline toolbar is one row that scrolls sideways, with 44 px targets. It wrapped to six rows and
  pushed the tracks below the first screen.
- The Final Cut handoff folder's `Read me.txt` names OpenCutRoom as what exported it, not the engine it is built on.
- The assistant didn't hear what was said inside a compound clip: its captions, its transcript of the edit and music
  dipped under speech left those lines out, while it reported that everything was covered.

- The assistant was not told how to make most edits when it ran on an API key or a cloud provider: Claude Code cut the
  description of the editing tool at 4,096 characters, which dropped the list of edit operations, so models guessed their
  names and fields and retried. The whole description is now sent.

## [0.3.0] - 2026-12-28

### Added

- The web app transcribes by itself: whisper.cpp is built into the image, so transcripts, cutting by text and captions
  work with no other app. Each file is transcribed as you add it, as in the desktop app, and the first one downloads the
  models (about 1 GB). An OpenTranscribe
  engine, when set up, is still used instead.
- Separating a sound: choose the quality (fast, balanced or best) and try another take. A run can be repeated exactly
  through the API, with the seed its job reports.
- Setup can take the audio engine's models from a folder already on your computer instead of downloading them again
  (`CUTROOM_ENGINE_DOWNLOADED_DIR`).
- **Transcribe again** in the Transcript panel redoes the words of a file that already has a transcript, for example
  after turning on the OpenTranscribe engine. Cuts stay as they are.

### Changed

- OpenTranscribe audio engine contract 1.23; older engines still work. Work the engine asks to come back for waits without
  using up its tries, work that failed is tried five times at most, and anything final stops at once.
- When the audio engine refuses something, the message says why in plain words, such as a protected file or a full disk.

### Fixed

- `engine-models` with no name now installs what a new install was missing: the word-timing model (word times measured
  on the sound, not only the recogniser's own), sound events and noise removal.
- Turning the audio engine off (or changing to a shared one) left its container running, holding the graphics card.
  `start` and `stop` now remove containers that setup has dropped.
- Installing a sound separation model also installs the encoder it cannot work without.

## [0.2.1] - 2026-12-27

### Added

- The licence of every picture, video, sound and voice model is shown where you choose it, with warnings for
  non-commercial ones; Settings > About lists the AI models with licences and credits.
- Setup finds and joins OpenSpeakers for narration (`--openspeakers`).
- OpenTranscribe audio engine contract 1.22, a memory budget for the engine
  (`OT_ENGINE__GPU__VRAM_BUDGET_MB`), and `engine-models` prepares the models for the card or the processor.

### Fixed

- Sound facts no longer fail for a file that has a transcript.
- Audio clean-up is tried again when the graphics card is full part-way.
- A failed listening job says why, and so does audio separation when the engine does not offer it.
- Settings no longer has two sections called "AI models".

## [0.2.0] - 2026-12-27

### Added

- **Make a video**: a box on Projects that turns a sentence into a first cut. Pick footage from the library (search or
  album) or from your computer, approve once, and the project, footage, music and request follow, also after a reload.
  With the write key, **Draft it in the library** and **Send to the library** buttons.
- **Titles**: six templates, add and edit titles, and safe zones for 9:16, 4:5 and 1:1 with caption warnings.
- **Video scopes** beside the player.
- **Several films at once**: export several mixes in one go, set up for YouTube, Shorts, Reels or TikTok, with a
  check of each finished file.
- **Reel check**: the assistant checks a finished reel against what was asked.
- **Open WebUI tools**: create a project, find in the library, pull items and start a reel.
- **Gap fills** can lead into the next shot when the video model takes a last frame.
- **Sound facts**: the assistant can ask where the laughter, loud moments, long pauses and raised voices are.
- **Library overview**: the assistant sees many clips at once as labelled contact sheets; blurred areas are kept out.
- **Reel music**: list and add library tracks with their licence and credit; a memory keeps its song.
- **From a sentence** and **send to library**: a first-draft memory from a prompt, and project footage sent to
  OpenProcessor. Both only when you start them, with the write key.
- **Per-model context and inputs** for local models, with fields on the settings page.
- **Media bin**: add library picks to an open project, folders, set aside and restore, ratings, keywords, filters.
- **Colour grade panel**: wheels, curves, hue bands, qualifier, tracked window, matte view, saved stills.
- **Cameras panel**: up to nine synced angles; click or press 1 to 9 to cut.
- **Double-check** in the chat: switch it on before you send, and once the edit is saved the assistant goes over it
  again, fixes clear mistakes and flags what needs your decision. It is off for each new request, as it takes more time
  and tokens.
- **Restore** in the transcript: choose words the video leaves out (struck through) and they return where they were cut,
  in sync on every track, a whole cut or only some of its words.
- **Reorder by transcript:** drag or key paragraphs and words into another order; the picture, sound, captions and
  markers under them move together, as one undo step.
- **Quick actions:** clips from a long video, chapters, multicam by speaker, automatic mix, a rough cut from a script,
  and free music, sound or clips from the web. New skills: `/chapters`, `/script-cut`, `/auto-mix` and `/find-music`.
- **Beats:** show a music file's beats on the timeline and snap to them.
- **Replace** and **Fit to fill** a clip from the source monitor, and split a clip at its picture's shot changes.
- **Library facts:** what OpenProcessor knows about pulled files, and measured sharpness, cuts and faces for other
  videos. The assistant ranks shots by them (`media_facts`, `shot_candidates`), every request starts from a short line
  about each library file, and the editor's rating and keywords count. Library search also takes place, dates,
  favourites, sharpness and kinds of object.
- **Suite setup:** setup finds OpenProcessor and the audio engine (a shared one, or one of our own with
  `./opencutroom.sh engine-models`). Each Settings card, `./opencutroom.sh health` and `cutroom services` say what a
  service can do and why something is missing. OpenProcessor takes a separate, optional write key.
- **OpenTranscribe engine:** one client for transcripts, speakers, clean-up, separation and loudness, over HTTP or as a
  named client of a shared engine. Speakers are found once over a whole recording, so a person keeps one name.
- The assistant can be told each model's context and compaction size (`PATCH /api/assistant`).
- Music and sound effects from the Generate page and the assistant, through Hearth (OpenSoundRoom), with the
  cut's length and tempo filled in; listen, then add one for review. Model, version and licence stay with the
  file.
- Search Openverse and Freesound for free music and sound effects from the Media panel, hear them, and add one
  with its licence and credit line. The assistant has `search_sounds` and `add_sound`, and `/find-music`
  starts with these libraries.
- Fit music: a song is cut on its bars to end with the video or at a length you give, from the inspector, the
  assistant or `/music-fit`.
- Smooth slow motion: a slowed clip gets true in-between pictures, up to 60 seconds as it plays.
- Styles page: learn a style from reference videos, pick one per project, and see saved shots.
- Level meters under the player, and a button that measures the finished mix's loudness.
- Two frames side by side over the player while you ripple, roll, slip or slide.
- Keyframe curve editor with cubic-bezier handles; keys for crop and mask.
- Changeable keyboard shortcuts with Final Cut Pro and DaVinci Resolve presets.
- Import a Final Cut Pro project (FCPXML) as a change to review, from Media > Add or the Export page; missing
  footage is named, and what could not be carried over is listed.

### Changed

- The editing engine is Scarlet v0.1.1666 (was v0.1.1538), with OpenCutRoom's 13 patches moved onto it and a 14th for
  outside speakers, library facts, context sizes and closed files. Among its own fixes: the engine no longer freezes or
  closes itself on recordings of about two hours and up while it places a transcript's last words, keeping or rejecting
  a change on a long video no longer stalls, and stills of iPhone HDR footage match playback. The engine updates its
  library on the first start: make a backup before you update.
- The engine no longer runs a final check of its own after a first cut or a large edit.
- The texts for a new sound, a take and a filled gap say that it waits in **Review** instead of that it is in the cut.
  They open the Review tab, and a take that waits says so in place of **Use**. The assistant is told the same.
- Setup refuses a password shorter than 12 characters, which the server would refuse.
- With Claude Code mounted, its read rules are given as managed settings, because the engine's way of starting it
  ignores a user settings file. An organisation's own managed settings replace them.
- Setup offers the shared `open-suite` network only when `CUTROOM_SUITE_NETWORK` names it, no longer because it
  exists. An install that already uses `docker-compose.suite.yml` keeps it. Suite addresses and keys in `.env` now
  reach the app without that file.
- A music file with an unclear tempo shows no beat grid.
- Updated vite, @lucide/svelte, thiserror, dirs and the Rust build image; cutroom-mcp is now linted and
  formatted.

### Security

- The assistant's model gets a person's name only where someone confirmed the face in a video. Names on photos, names of
  faces the library only recognized and the library's list of people are no longer sent, and the `list_people` tool and
  the people filter of `find_moments` are gone. A person hidden in the library is no longer named from a photo.
- The desktop assistant's shell and file tools can no longer read the app's files that hold keys and sign-ins.

### Fixed

- **Split at shot changes** and **No style picked** work: both asked the editing engine at a wrong address and failed.
- OpenProcessor's own photo and video library is found. It is never in OpenProcessor's project list, so OpenCutRoom said the key saw no library.
- The write key needs `curation.read` too; the docs listed two of the three scopes.
- A new, empty project can generate. **Generate** stayed greyed out until a clip was on the timeline.
- **Keep** on a change the assistant had already made now shows it as kept. Before, the card did not change.
- Settings shows your chosen default model before a test has listed it, and two media filters are no longer cut off.
- The assistant works with your own Claude Code mounted into the container (`docker-compose.claude.yml`). Before,
  it said no assistant was connected.
- A restart while the library is drafting a memory no longer makes a second one when you ask again.
- Switching to a camera keeps the grade that camera has elsewhere on the video. Before, the new shot came in ungraded.
- A film of a mix that is not open in the editor is drawn with that mix's own cut, size and frame rate. Before, it
  took the open mix's and was refused when the two differed.
- The suite and generation clients use `HTTP_PROXY`, `HTTPS_PROXY` and `NO_PROXY`; home-network addresses always go direct.
- Jobs: a cancelled queued job never runs, a finished job keeps its first result, a stopped pull keeps what it imported,
  a full queue answers 429 with `Retry-After`, and leftover temporary files are swept at start.
- Data folder and database permissions are private; OpenTranscribe setup is retried while its address is set.
- **Desktop:** the app now uses the terminal's Claude Code sign-in. If you signed in only inside desktop 0.1.1, sign in
  again.
- Signing out waits for the server's answer, so the request is no longer cut off.
- A mix opens after the edits before it are saved; muting keeps the clip's level; Insert reuses the sound track; SRT
  files without index lines import; several other timeline, player, transcript and chat fixes.
- Setup checks the system and Docker Compose version, removes the GPU overlay where Docker sees no GPU, shows the
  log when a start fails, and names a locally built image `<version>-local`.
- Long tool results to the assistant drop whole entries and keep the next-page cursor.
- A sound, take or gap job stays on the mix it was started from (or, from the assistant, the mix of its request), even
  when another mix is opened before it ends.
- `opencutroom.sh` finds Claude Code again after it updated itself.
- Setup expands `~` in a folder answer, asks again for a footage folder that does not exist, and updates an install in
  place when it is run inside it.
- The engine build asks for no more CPUs than Docker has.
- A submitted job runs to its end when the page that asked for it goes away.
- Stopping the server takes a bounded time when a request stays open.
- Saving an AI provider keeps nothing when the assistant host could not be told.
- A long film's final join is no longer stopped after 30 minutes; that step has 2 hours.
- The inspector's position between partial keys now matches the render.
- Sound jobs and sound files no longer show as pictures or broken frames; Settings names sound models.

## [0.1.1] - 2026-12-24

### Added

- Settings > About credits Scarlet and, for filler-word detection, "Powered by Desert Ant Labs", with links.
- The Docker image carries Go's licence (`/licenses/go.txt`) for Scarlet's `scarlet-artifacts` helper, and the release
  check refuses an image without it.

### Changed

- Blurred and pixelated clips play smoothly in the viewer: the preview draws the effect on the smaller preview copy,
  scaled so it looks the same as the export (engine patch 0013). Exports are unchanged.
- A film export is no longer stopped after 5 hours 30 minutes. It is stopped when its render makes no progress for
  30 minutes, or after 48 hours, so a long film rendered on the CPU can finish.

## [0.1.0] - 2026-12-23

### Changed

- The published Docker image no longer includes Claude Code; mount your own with `docker-compose.claude.yml` (setup offers it
  when Claude Code is installed), or build an image for yourself with `CLAUDE_CODE_VERSION`.
- Requests to `/api` and `/engine` that a browser marks as made by another page (`Sec-Fetch-Site`) are refused.
- Changing `CUTROOM_PASSWORD` ends the sessions made with the old one. Upgrading ends the sessions there are now.
- Sign-in attempts are no longer queued: one is checked at a time for each address (eight in all), and the rest are
  answered 429. Every answer that is not a page carries a `Content-Security-Policy` that runs nothing.
- The engine proxy accepts up to 32 MiB, the engine's own limit, for a proposed timeline change and an OTIO import
  (it stopped them at 2 MiB). Other JSON stays at 2 MiB.
- Behind the home gate, `CUTROOM_GATE_LOGOUT_URL` (optional, `https`) makes **Sign out** go on to the gate's sign-out.
- Behind the home gate, `docker-compose.gate.yml` joins this app's own network, `gate_opencutroom`, instead of
  `homelab_gate`, which every app shared. The gate makes it; `homelab_gate` is no longer used.
- Licensed under the GNU AGPL-3.0-or-later, like the other suite apps. Scarlet's copied code keeps its MIT
  licence, and its copyright line now names its real holders.

### Added

- Licences shipped and shown: the image (`/app/licenses`) and the desktop packages carry LICENSE, NOTICE and the
  third-party licences of every crate, npm package and bundled program, made at build time by
  `scripts/licenses/third_party.sh`, which also stops a build on a licence `deny.toml` does not allow. Settings > About
  shows them with the version and a link to the source, the sign-in page links the source, and `/licenses/` serves
  them as text. NOTICE now says Scarlet is patched, drops LTX-Desktop as a code source (ideas only) and lists the
  programs shipped beside OpenCutRoom, with a written offer of the FFmpeg source for the macOS and Windows packages.
- `CUTROOM_PORT` sets the host port (5673 unless set), so a second instance can share an address with the first.
- Behind a home gate (web app, off by default): with `docker-compose.gate.yml`, a request carrying the gate's shared
  secret and `Remote-User` is signed in without the password (`CUTROOM_GATE_SECRET_FILE`).
- Project scaffold: Rust workspace (`crates/`), Svelte frontend from the Cropwright kit, `cutroom-mcp`, the Scarlet
  engine pin and build script (`engine/`).
- Editor (wave A): runes timeline on Scarlet's operations with trims, snapping, waveforms and engine undo; chat with
  skills and questions; transcript with search and strike-to-cut; projects, editor layout, stream player, review
  cards, media bin and login; `cutroom-mcp` tools, skills and the settings page.
- Editing tools: one-click AI edits and four skills (tighten pauses, beat cut, B-roll from the library, vertical
  short); a clip inspector for effects, audio, transitions and captions; mixes in other shapes.
- `cutroom` server: config, SQLite store, durable jobs, engine supervisor and proxy, login, `/api`, the OpenAPI
  contract and the transcription adapter.
- Local image and video generation through Hearth, with takes and gap fill.
- Suite: OpenProcessor library calls, the pull job, the From album dialog and the `pull_moments` tool.
- Exports: film export and the Final Cut handoff as jobs, library ingest and the export page.
- Audio clean-up, stem separation and narration through the shared audio engine and OpenSpeakers.
- Tauri 2 desktop app for Linux, Windows and macOS, with build scripts.
- Docs site, security and contributing guides, issue and pull request templates, Dependabot and `opencutroom.sh`.
- AI providers: Claude sign-in, API keys, local models and agent CLIs; an Open WebUI tool server with scoped keys.
- The image ships Scarlet's checksum-pinned Chrome for Testing headless shell, so captions and motion graphics
  render in the web app (`SCARLET_CHROME`).
- `docker-compose.sandbox.yml`, seccomp and AppArmor profiles that let the assistant's shell sandbox run. Off by
  default until the read-deny settings for cutroom's data ship.
- `docker-compose.test.yml` passes `ANTHROPIC_API_KEY` from `.env` for the AI tests.
- `.env.example` and the configuration page list every setting, secrets with their `_FILE` form; the compose files pass
  them to the app, and `docker-compose.audio.yml` mounts the folder shared with the audio engine.
- `cargo deny` (`deny.toml`) and an API-types check, as hooks that CI runs.
- CI: Node and the pinned Scarlet build (cached by pin and patches), checksum-verified hadolint, Rust with sccache,
  and both hook stages on all files; an image workflow with the Trivy gate; a docs workflow for GitHub Pages.
- Hooks: desktop crate fmt, clippy and test; cutroom-mcp vitest; Scarlet copy check; compose overlays; shell tests
  for `engine/prepare.sh` and the container entrypoint.

### Fixed

- `engine/prepare.sh` applies `engine/patches` whatever git repository surrounds `engine/` (`GIT_CEILING_DIRECTORIES`),
  and the image builds the engine from the pin with the patches through the same script, not from a host's tree.
- The GPU overlay asks for the `gpu` capability only, so NVENC keeps `compute` and libcuda.
- HOME, TMPDIR and Scarlet's video folder live under `/data`, and the root filesystem is read-only: render scratch and
  caches no longer grow in the container layer.
- A missing data folder stops `docker compose up` with an error instead of becoming a root-owned folder; an unwritable
  one makes the container explain and wait instead of restarting in a loop. `cutroom.sqlite` is kept at mode 0600.
- A 60 s stop grace period lets cutroom stop the assistant host and the engine in order.
- The runtime image carries only production dependencies; base images are pinned by digest; `npm ci` and
  `cargo build --locked`.

[Unreleased]: https://github.com/davidamacey/OpenCutRoom/compare/v0.5.0...HEAD
[0.5.0]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.5.0
[0.4.1]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.4.1
[0.4.0]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.4.0
[0.3.0]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.3.0
[0.2.1]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.2.1
[0.2.0]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.2.0
[0.1.1]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.1.1
[0.1.0]: https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.1.0
