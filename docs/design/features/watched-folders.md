# Import new files from a watched folder automatically

Size: M\
Depends on: nothing

## Summary

You will be able to choose a folder on the server for a project to watch. Each new video, sound or picture that lands in
it (a card copied over, a recorder that writes to a share, a phone that syncs) joins the project by itself, in the media
folder you chose. The media panel shows what is watched, what came in lately and what went wrong, and you can stop at any
time without losing a file.

Today every file has to be added by hand. Scarlet's engine, which OpenCutRoom runs on, already does the watching; our page
has no way to turn it on.

## What exists today

**The engine does all the work.** (built source in `engine/.scarlet`)

- Routes, `apps/server/src/routes/watchedFolders.ts`:
  - `GET /projects/:id/watched-folders` gives `{folders: WatchedFolder[]}`
  - `POST` the same address with `{folder, recursive?, mediaFolder?}` (strict) gives `{watch}`
  - `DELETE /projects/:id/watched-folders/:watchId` gives `{ok: true}`
- They are refused only for a headless engine, and ours is not (`crates/cutroom-engine/src/supervisor.rs`, module comment).
- `WatchedFolder` (`packages/shared/src/api.ts:648`): `id`, `name`, `folder`, `recursive`, `mediaFolder`, `error`,
  `waitingForSpace`, and `results`: the 50 latest, each `{name, at, mediaId?, error?}`.
- An event `watched_folders.updated` with the `projectId` goes out on every change. It reaches the page's WebSocket: it is
  kept only from linked computers (`apps/server/src/ws.ts`, `LOCAL_ONLY_WS_EVENTS`).
- The client has only `engine.watchedFolders(projectId)` (`packages/shared/src/client.ts:314`). Adding and stopping need our
  own calls.

**How it behaves** (`apps/server/src/services/watchedFolders.ts`), which the page must tell the user truthfully:

- it looks every 5 seconds, and takes a file once it has not changed for one full look, so a copy still running is not taken
- **files already in the folder are not imported**, only what arrives later
- at most 5,000 entries with all subfolders, 32 levels; more gives "Choose a smaller folder with no more than 5,000 items."
- skipped without a word: names that start with `.` or `~`, links, hard-linked files, names of half-finished downloads,
  types that are not media
- a file taken out of the project is not brought back
- a full disk pauses it and names the files that wait; it goes on by itself
- it survives restarts; it pauses while the project is in the trash
- the same folder with other options answers `already_watching`

**Ours:**

- The import guard reads `folder` in every JSON body to `/engine/*` and holds it to the media folders
  (`crates/cutroom-server/src/import_guard.rs`, `PATH_KEYS`). Its test `every_engine_body_that_names_a_file_is_held_to_the_folders`
  already has this very body. **Nothing on the server blocks the feature and nothing there changes** (apart from the folder
  list in task 1).
- `engineEvents.on(listener)` (`frontend/src/lib/engine/events.svelte.ts`) gives every event; `MediaLibrary.apply` shows how
  one is matched to a project.
- `clearProjectStyle` (`frontend/src/lib/styles/api.ts`) shows how to call an engine route the client lacks.
- Scarlet's own panel is React (`apps/web/src/components/media/WatchedFolders.tsx`): read it for the wording and the states;
  **write ours anew**, nothing is copied.

## Design

### What the user sees

In the media panel, below the file count, a section **Watched folders**, folded when there is none:

- **Watch a folder** opens a dialog:
  - the shared server folder list, with **Watch this folder** for the open folder
  - **Include subfolders** (off)
  - **Put new files in**: a media folder of the project, starting with the one shown in the panel
  - the words: "New files are added on their own once they have finished copying. Files already in the folder are not
    added." and, when transcription is on, "They are transcribed like any file you add."
- Each watched folder shows its name (the full path as a tooltip and to screen readers), "Includes subfolders", "New files go
  to Interviews", and the latest three results with a time; **Show all** gives the rest.
  - a result with a `mediaId` opens that file's details; one with an `error` shows the reason
  - a folder with an `error` shows it as a warning. For `waitingForSpace`: "The disk is full. Waiting: a.mov, b.mov"
- **Stop watching** asks first: "Stop watching Card 1? The files it added stay in the project."

When a file comes in, its row appears through `media.updated` as for any import. No toast for each file: a card with 200
clips would bury the page.

### Data flow

New `frontend/src/lib/media/watched.svelte.ts`, class `WatchedFolders`:

- `folders`, `loaded`, `error`, `start()`, `refresh()` (use `coalesce`, as `MediaLibrary` does), `watch(folder, options)`,
  `stop(id)`.
- Reads again on `watched_folders.updated` and on `project.subscribed` (a reconnect), both for its own project only.
- `watch` and `stop` return the reason when refused; the dialog shows it and stays open.

New `frontend/src/lib/media/watchedApi.ts` with `addWatchedFolder` and `removeWatchedFolder`: `sessionFetch` on
`${ENGINE_BASE}/api/projects/<id>/watched-folders`, `AbortSignal.timeout(60_000)` for adding (the first look at a slow
network folder takes time) and 30 seconds for stopping, the body read to its end. On a refusal, throw with the engine's own
message from the error body, not "failed (400)". If a helper for that exists by the time you start, use it.

Engine messages speak of what the user chose and can be shown as they are.

### API and settings

No new route, setting or engine patch.

*Rejected:* watching from Rust with a file-notification library. The engine's watcher exists, handles restarts, half-copied
files and full disks, and notifications do not work over network shares, which is where cameras and recorders write.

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

### Task 2. Let an e2e test change the media folder

*missing-files* and *watched-folders* both need this. **Skip it if `E2E_MEDIA_DIR` is already in `scripts/e2e.sh`.**

The stack reads its media from `$work/media`, but `run_browser` (`scripts/e2e.sh:146-161`) does not mount that folder in
the browser's container, so no test can move a file or add one.

- In `run_browser`, when the script started the stack itself (not with `E2E_ATTACH_APP`), add
  `--volume "$work/media:/e2e-media"` and `--env E2E_MEDIA_DIR=/e2e-media`. The app keeps its own read-only mount.
- In `frontend/e2e/support/env.ts`, add `mediaDir: process.env.E2E_MEDIA_DIR ?? ''` to `stack`. A test that needs it
  calls `test.skip(!stack.mediaDir, 'needs the media folder of a stack scripts/e2e.sh started')`.
- Tests run side by side and share this folder. A test makes a folder of its own there (`test.info().testId` in the
  name), copies a fixture into it, and removes it at the end. It never moves or deletes the shared fixtures.

### Task 3. Calls and state

- Add `watchedApi.ts` and `watched.svelte.ts`.
- Tests first, `frontend/src/lib/media/watched.test.ts` (tier `unit`; mock `#lib/engine/client.js` and `watchedApi.js` as
  `library.test.ts` does): an event for another project reads nothing; its own event reads once even when three come
  together; a refusal is returned with the engine's words and the list is unchanged; `project.subscribed` reads again.

### Task 4. The section and the dialog

- Add `frontend/src/lib/components/media/WatchedFolders.svelte` and `WatchFolderDialog.svelte`; put the section into
  `MediaBin.svelte`. Reuse `Modal.svelte`, `ConfirmDialog.svelte`, `ErrorState.svelte`, `Icon.svelte`, and the folder choices
  `MediaBin` already has (`folders`).
- Tests first, `WatchedFolders.test.ts` (tier `unit`): an error shows as a warning with its text; `waitingForSpace` names the
  files; three results, then all; **Stop watching** calls nothing until confirmed.

### Task 5. End to end

- New `frontend/e2e/watched-folders.spec.ts` (tier `e2e`), with `stack.mediaDir` and a folder of its own:
  - put `card.png` in the folder, watch it, then copy `bars.mp4` into it: `bars.mp4` joins the project (allow 30 seconds:
    two looks of 5 seconds and the import), `card.png` does not, and the result is listed
  - with "Put new files in" set to Interviews, the file is in that folder
  - stop watching, copy another file, wait 15 seconds: it is not added; the first stays
  - watching the same folder again with subfolders on shows the engine's refusal in the dialog
- Write the file under a dot name and rename it into place, or a slow copy can make the test flaky. Test the half-copied case
  separately, if at all: append to a file for 8 seconds and check that it comes in once, whole.

### Task 6. Documentation

- `docs-site/docs/user-guide/media.md`: a section "Watch a folder" with the rules above in plain words, including the 5,000
  limit and what is skipped.
- `docs-site/docs/operations/troubleshooting.md`: "A watched folder does not add files".
- `docs-site/docs/getting-started/comparison.mdx` names a watched folder among what only Scarlet has: change it.

## Security and privacy

- Watching itself sends nothing anywhere. **But each new file is transcribed as an import is**: with a cloud transcriber
  chosen, its sound goes there without anybody pressing a button for that file. The dialog says so before it starts. Our rule
  is that only footage the owner picks goes to a cloud; choosing the folder is that pick, which is why the words matter (J2).
- The folder must lie in the media folders; the guard sees to it. The page never sends another key with a path.
- File and folder names are untrusted text; Svelte's escaping, never `{@html}`.
- Bounds are the engine's: 5,000 entries, 4 imports a look, one folder at a time.
- The media folder stays read-only. Files are linked in place or copied, never moved or changed.

## Done when

- A video copied into the watched folder is in the project, playable, without touching the page.
- What was there before is not added, and the dialog said so beforehand.
- Two open tabs both show a folder added in one of them.
- After `./opencutroom.sh restart` the folder is still watched and a new file still comes in.
- Stopping leaves the project's files alone.
- `npm run check`, `npm test` and `scripts/e2e.sh e2e/watched-folders.spec.ts` pass.

**Needs a person:**

- a real network share: watch it, disconnect it, connect it again, restart the server. The engine recognises the folder by its
  drive; a share without creation dates may come back as "This folder has changed. Stop watching and choose the original
  folder again." Write down what happens in the troubleshooting page.
- a real camera card or a long recording that is still being written.

## Traps

- **A test that puts the file in before watching** shows nothing for ever, and that is right.
- Hard-linked files are skipped without a word, so a test (or a user) that links instead of copying sees nothing happen.
  `cp` it.
- A folder reached through a link inside the media folder is refused. `GET /api/files` lists such folders, so show the
  refusal; do not hide the folder.
- `results` with an `error` have no `mediaId`: do not make them links.
- A file removed from the project keeps its line under results. Pressing it must not open an empty dialog.
- The `folder` field comes only to the page's token. Do not fall back to an empty path in the interface when it is absent.
- The section must not poll. The event is there; polling hides a broken subscription.

## Judgement calls for the owner

- **J1. "Also add what is there now".** The engine skips existing files. The page could import them one by one first.
  *Recommendation:* not now; the list right above offers **Import** for each. It becomes worth it with an "import the whole
  folder" feature.
- **J2. Watching with a cloud transcriber on.** *Recommendation:* allow it, with the sentence in the dialog. Refusing would
  surprise people who chose that transcriber for everything.
- **J3. A sign on the Projects page** that a project is watching. *Recommendation:* no; add it if people forget their watches.
