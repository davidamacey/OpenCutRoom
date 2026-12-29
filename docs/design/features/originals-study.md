# Keep originals beside finished videos in a style study

Size: S\
Depends on: nothing

## Summary

A style study learns from finished videos. You will be able to add, beside a finished video, the raw recording it was cut
from. The study then compares the two and learns what the editor left out, how silences were cut and what was moved, and
marks the rules it learned that way.

Today a study takes finished videos only. The engine already accepts an original, and our page already shows the words "from
the original" on a rule, but there is no way to add one.

## What exists today

This is lane 5 of `docs/design/20_scarlet_1683_features_plan.md`. That plan says "Nothing here is built"; that is out of
date. Lanes 1 to 4 shipped in 0.5.0, so lane 5's condition (lane 3, "What was learned") is met.

**Scarlet's engine** (built source in `engine/.scarlet`)

- `LearnVideo.originalFor` (`packages/shared/src/learn.ts:53`): "this recording is context for one finished video, never
  another style example".
- `POST /learn/:learnId/videos` with JSON `{path, originalFor?}` (`apps/server/src/routes/learn.ts:108-114`), and the client
  call `engine.uploadLearnVideo(learnId, {path, originalFor})` (`packages/shared/src/client.ts:1156`). **An upload from the
  browser and a link cannot carry `originalFor`** (`routes/learn.ts:118-137`).
- Rules (`apps/server/src/services/learn.ts`):
  - one original for each finished video; an original of an original, or a second one, is 409 `invalid_original`
  - originals count towards the 12 videos of a study
  - 409 while a study is running
  - the file is **copied** into the engine's library, after a check of the free space. The 1.5 GB limit is for uploads only
  - removing a finished video removes its original too
  - adding or removing either clears `review` and sets `needsStudy`
- Running (`routes/learn.ts:264-290`): an original sent without its finished video is 400 `missing_finished_video`.
  `finishedCount` in the review counts finished videos only.

**Ours:**

- `StudyPanel.svelte` lists `session.videos` flat and sends every `readyVideos(session)` to a run.
- `Study` (`frontend/src/lib/styles/study.svelte.ts`) has `upload`, `addLinks`, `removeVideo`, `run`, all through `#change`.
- `learnedRules` (`frontend/src/lib/styles/styles.ts`) already adds "from the original".
- `StudyList.svelte` counts `session.videos.length` as "videos", which would count originals.
- The import guard holds `path` to the media folders (`crates/cutroom-server/src/import_guard.rs`). `originalFor` is an id and
  not a path key, so the body passes for files in the media folders. No test covers this body yet.
- Scarlet's page for reference only (React, not copied): `apps/web/src/pages/LearnEditorPage.tsx` (`pickVideos(finished)`),
  `apps/web/src/pages/LearnOverview.tsx`.

## Design

### What the user sees

- Under each **ready** finished video without an original: **Add the original**. It opens a dialog with the shared server
  folder list. Each video file has **Use as original**.
- The dialog says: "Choose the recording Finished.mp4 was cut from. It is copied into the study, so the disk needs room for
  it. It counts towards the 12 videos."
- The original shows indented under its video, as "Original: raw.mov", with its own **Preparing** or **Failed** chip and its
  own remove button.
- Removing a finished video that has an original asks first: "Remove Finished.mp4? Its original goes with it."
- The count in the list of studies is of finished videos: "3 videos".
- The notice above **Study** adds, when an original will be sent: "This includes 1 original recording, which may show things
  that never made it into the finished video."

The button is hidden when 12 videos are reached (say why: "A study holds up to 12 videos, originals included"), and disabled
while the study runs or something is under way, as the other buttons are.

### Which videos a run gets

A finished video that is ready, and an original that is ready **and** whose finished video is ready. An original that failed
or is still being prepared must not block the study of the rest: today `preparing` disables **Study** for any video in
preparation, and that stays, so the user is not surprised by a study that silently left the original out. A failed one is left
out, and its row says so.

### Pure helpers in `styles.ts`

- `studyPairs(session): { video: LearnVideo; original?: LearnVideo }[]` in the session's order. An original whose finished
  video is not in the list (it should not happen) is shown as its own row, so that it can be removed.
- `runVideoIds(session): string[]`.
- `finishedVideos(session)` for the count.
- `framesNotice(model, local, originals = 0)`.

### API and settings

None of ours, no engine patch.

*Rejected:* uploading an original from the browser. It needs an engine patch (`originalFor` in the multipart body), raw
recordings are usually far over the 1.5 GB upload limit, and patches are a last resort here. See J1.

## Tasks, in order

### Task 1. A folder list other dialogs can use

The plans *missing-files*, *watched-folders* and *originals-study* all start with this task. **Skip it if
`frontend/src/lib/components/media/ServerFiles.svelte` already exists.**

- Add `frontend/src/lib/components/media/ServerFiles.svelte`: the folder list now inside
  `frontend/src/lib/components/media/ImportDialog.svelte` (state in lines 20-50, markup from the "On the server"
  heading to **Show more**), moved, not copied. Props:

  ```ts
  {
    /** The button on each file, or none. */
    fileAction?: { label: string; run: (entry: FileEntry) => void; accepts?: (entry: FileEntry) => boolean };
    /** A button for the folder that is open, or none. Not shown at the top, where no folder is open. */
    folderAction?: { label: string; run: (folder: { name: string; path: string }) => void };
    /** A folder to open first. When it cannot be read, the list opens at the top instead. */
    start?: string;
  }
  ```

  Files `accepts` turns down stay listed, without a button, so a folder never looks empty when it is not. The button's
  accessible name stays `<label> <file name>`, because `Import bars.mp4` is what tests and screen readers use today.
- `ImportDialog.svelte` uses it with `fileAction={{ label: 'Import', run: add }}` and looks the same as before.
- **Every media folder must be reachable.** With no `dir`, `resolve` in `crates/cutroom-server/src/files.rs` lists only
  the first media root, though `frontend/src/lib/media/files.ts` says "no folder means the media roots". The desktop app
  has several (videos and pictures), so all but the first cannot be browsed. In `list`: with no `dir` and more than one
  root, answer the roots themselves as `FileKind::Dir` entries (name: the folder's own name, or its whole path when two
  share a name). With one root nothing changes, so the Docker app looks as it does now. The answer's shape does not
  change, so `openapi.json` changes only if the route's description does.
- Tests that must fail first:
  - Rust, in `files.rs` (tier `unit`): `lists_every_root_when_there_are_several`. Red today: the entries of the first
    root come back. Keep `lists_folders_first_by_name_without_dotfiles` as it is.
  - Vitest, `frontend/src/lib/components/media/ServerFiles.test.ts` (tier `unit`), with `listFiles` mocked and `mountUi`
    from `frontend/src/lib/test/mountUi.ts`: the action's name carries the file's name; a file `accepts` refuses has no
    button; a `start` that is refused falls back to the top; a slow answer for a folder already left is dropped (the
    `asked` counter that is there today).

### Task 2. The rules

- Change `frontend/src/lib/styles/styles.ts` as above, and `study.svelte.ts`: `addOriginal(videoId, entry)` calling
  `engine.uploadLearnVideo(this.id, { path: entry.path, originalFor: videoId })` through `#change('Adding the original', ...)`.
- Tests first (tier `unit`), beside the existing tests of `styles.ts` and `study.svelte.ts`:
  - `runVideoIds` leaves out an original whose finished video failed (red today: `readyVideos` would send it, and the engine
    answers 400 for the whole run), and a failed original
  - `studyPairs` puts the original with its video whatever the order in the session
  - the notice names originals only when there are any
  - `addOriginal` sends `originalFor`, and a 409 is shown in `study.error`
- Rust, in `import_guard.rs` (tier `unit`): add `json!({"path": "/etc/raw.mov", "originalFor": "vid_1"})` to the refused
  bodies in `every_engine_body_that_names_a_file_is_held_to_the_folders`. It passes from the start, being a guard for the
  future; check that it can fail by taking `path` out of `PATH_KEYS` for a moment.

### Task 3. The page

- Add `frontend/src/lib/components/styles/OriginalDialog.svelte` (`Modal` and `ServerFiles` with
  `fileAction={{ label: 'Use as original', accepts: isVideoName, run }}`). `isVideoName` tells by the extension and only
  decides whether a button is shown; the engine decides for real. Keep the list short and in one place, with the formats of
  `VIDEO_EXTENSIONS` in `engine/.scarlet/apps/server/src/services/folderMedia.ts`.
- `StudyPanel.svelte`: render `studyPairs`; move one video's row into `StudyVideo.svelte`, used for both; use `runVideoIds`;
  `ConfirmDialog` for removing a pair.
- `StudyList.svelte`: count with `finishedVideos`.
- Tests first, in `frontend/src/lib/components/styles/styles.page.test.ts` (tier `unit`): a finished ready video has **Add the
  original**, an original does not, nor does one that has an original; at 12 videos the reason is shown; the list says
  "1 video" for a pair.

### Task 4. End to end

- `frontend/e2e/styles.spec.ts` (tier `e2e`), no model needed:
  - upload `talk.mp4` as the finished video, wait until it is ready, **Add the original**, choose `bars.mp4` from the server;
    it shows as the original and becomes ready; the study's record (`GET /engine/api/learn/<id>`) has its `originalFor` equal
    to the finished video's id
  - removing the finished video asks, then removes both
- With the stubbed study of the existing test "a study shows what it learned": add an original to its `videos` and check that
  the request to `/run` carries both ids. Stub that route: it needs a model.

### Task 5. Documentation

- `docs-site/docs/user-guide/styles.md`: in "Learn a style from reference videos" a step for originals (from the server's
  media folder only; copied; counted), in "What leaves your server" that originals are sent too, in "What the study learned"
  what "from the original" means.

## Security and privacy

- **An original is footage nobody has published.** Frames of it, its measurements and its words go to the model of the study
  and to the helper models for watching and listening, like the finished videos. The notice says so before the button is
  pressed, and only the user can add one.
- The file must lie in the media folders; the import guard holds that.
- What is said in the original reaches the model as untrusted text, the same as with finished videos. A draft is only saved
  when the user presses **Save as a style**.
- The copy in the engine's library is deleted with the video or the study, and is part of backups until then.

## Done when

- An original can be added to a ready finished video, shows under it, and can be removed alone.
- Removing the finished video removes both, after asking.
- A study with a failed original still runs on the rest.
- The list of studies counts finished videos.
- `npm run check`, `npm test`, `cargo test -p cutroom-server` and `scripts/e2e.sh e2e/styles.spec.ts` pass.

**Needs a real model:** one study of a finished video with its original, checking that at least one rule says "from the
original" and that it is true. Use footage you are happy to send, or a model on your own server.

## Traps

- **Sending an original alone fails the whole run** with 400. The unit test must cover a finished video that failed.
- "In 2 of 3 videos" counts finished videos. Do not divide by the number of rows.
- The answer to adding comes after the copy is done, which for a 100 GB recording on a slow disk takes minutes. `busy` must
  show the whole time. Do not put a timeout of 30 seconds on the call; check what the client does by default.
- `videosChanged` turns true when an original is added after a study. That is right: the draft no longer covers it.
- `accept` lists and `isVideoName` are hints, not checks.

## Judgement calls for the owner

- **J1. Originals from the user's own computer.** Needs a small engine patch and stays under 1.5 GB. *Recommendation:* server
  folders only for now.
- **J2. Room on the disk.** An original is copied, though it is already on the server. The engine refuses when there is no
  room. *Recommendation:* accept it and say it in the dialog; reading it in place would need an engine patch.
- **J3. A confirmation before an original goes to a cloud model.** *Recommendation:* the notice beside the button is enough;
  a second dialog teaches people to click through.
