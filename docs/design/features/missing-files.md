# Find a moved or missing file and link it again

Size: M\
Depends on: nothing

## Summary

When footage in your media folder is moved, renamed or on a drive that is not connected, the project shows which files
are missing. You press **Find file** and either pick the file or let OpenCutRoom search your media folders for it. Every
cut, transcript, rating and keyword stays. After one file is found, the others that moved with it are offered together.

Today the media list only says "The original file is missing". There is no way to point the project at the new place; you
would have to add the file again and redo the edit. The engine can already do the linking, so most of this is work on the
page.

## What exists today

**Scarlet's engine already links a file again.** (built source in `engine/.scarlet`)

- `PUT /projects/:id/media/:mediaId/relink` with `{path}` (`apps/server/src/routes/mediaImportAccess.ts:225`). It is
  allowed for the page's own token, and refused for a running assistant task and for a headless engine. Ours is not
  headless (`crates/cutroom-engine/src/supervisor.rs`, module comment).
- The client has it: `engine.relinkMedia(projectId, mediaId, path)` (`packages/shared/src/client.ts:350`).
- `relinkMedia` (`apps/server/src/services/ingest.ts:967`) probes the new file and refuses it when it is another
  recording: another kind, a length more than 0.5 s off, another picture size, or another 360° projection. The same bytes
  always pass. Files over 64 MB are accepted on length and size and fingerprinted afterwards.
- The media id, transcript, cuts and marks stay. It publishes the change, so open pages update.
- Error codes: `invalid_path`, `path_is_directory`, `path_not_found`, `probe_failed`, `picture_unreadable`,
  `kind_mismatch`, `different_file` (400), `source_changed`, `media_relinked` (409). The messages are written for people.

**How a file becomes "missing".** `missing: true` is worked out when media is read (`annotateMissingAsset`,
`apps/server/src/services/mediaPath.ts`) on `GET /projects/:id/media` and workspace reads. Only `storage: "linked"` files
are checked: those used in place from the media folder. Uploads and copies are never marked. **No event says that a file
went missing**; Scarlet's page asks again when its window gets the focus
(`apps/web/src/pages/MediaPage.tsx`, `locateFile`).

**Ours:**

- The import guard holds `path` to the media folders and cutroom's import folders
  (`crates/cutroom-server/src/import_guard.rs`, `PATH_KEYS`, `import_roots`), for `PUT` too (`proxy.rs`, `proxy_to`). A
  relink inside the media folders passes; anywhere else is refused with "Only files in the media folders can be imported."
  **Nothing has to be opened up.**
- `mediaState` (`frontend/src/lib/media/state.ts:15`) says "The original file is missing". The row
  (`components/media/MediaRow.svelte`) keeps its **Details** button, because `status` is not `failed`.
- `changesTimeline` (`state.ts`) already counts a change of `missing`.
- `MediaLibrary.refresh` (`frontend/src/lib/media/library.svelte.ts:32`) reads the list again.
- `GET /api/files` lists one folder at a time (`crates/cutroom-server/src/files.rs`, `api/files.rs`). There is no search.

## Design

### What the user sees

1. **A notice** at the top of the media panel while any file is missing: "3 files are missing" and **Find files**.
   When no media root can be read at all, it says instead: "The media folder cannot be read. Is the drive connected?" and
   offers **Check again**. Looking for single files is pointless then.
2. **On the row**: "The original file is missing" stays, with a **Find** button beside **Details**. The details dialog
   shows the old path and **Find file**.
3. **The Find dialog**, for one file:
   - the name, its length and picture size, and the old path
   - it starts to search at once: "Looking in your media folders". Results show name, folder and size, best first, each
     with **Use this file**
   - below, **Or choose it yourself**: the shared folder list, starting at the nearest folder of the old path that exists
   - a refusal is shown in the dialog in the engine's words ("That file is 0:41 long and the missing one was 1:12. Choose
     the original file."), and the dialog stays open
4. **The others**: after a file is linked, if other missing files can be found by the same move, the dialog says
   "4 more files were in the same place" with **Link them too**. It goes through them one at a time, shows a count, and
   lists by name those that were refused.

Nothing is ever linked without a press.

### Noticing

Read the media list again when the page becomes visible or gets the focus (`visibilitychange`, `focus`), at most every 5
seconds; `refresh` is already coalesced. Also after a relink. No polling while the page just sits there.

`MediaLibrary.refresh` updates the bin. The timeline reads `session.project.media`, so refresh the session too when the set
of missing ids changed (`session.refresh()`).

### The search route

`GET /api/files/find?name=&size=&ext=`

```json
{ "items": [FileEntry], "complete": true }
```

- `name`: the last part of the old path, required, 1 to 255 characters, no `/` or `\`. `size`: bytes, optional. The page
  gets it from `asset.fingerprintStamp.size` (`packages/timeline/src/mediaSchema.ts:159`); older imports have none.
- A file matches when its name is the same, ignoring case, **or** when `size` is given, is the same, and the extension is
  the same (a renamed file). Order: name and size, then name, then size.
- It walks the media roots with the rules of `read_folder`: dotfiles skipped, links that lead out skipped. Links to folders
  inside the roots are not followed at all, so a loop cannot happen.
- Bounds, as named constants: 20 results, 200,000 entries, 32 levels, 10 seconds. When one is hit, `complete` is false and
  the page says "Not every folder was searched. Choose the file yourself if it is not here."
- It runs in `spawn_blocking`, which cannot be cancelled, so the 10 seconds are checked inside the walk. One search at a
  time: a `tokio::sync::Semaphore` with one permit in `AppState`, taken with `try_acquire_owned`; a second answers 409
  `busy`, and the page tries once more after two seconds.
- A root that cannot be read is skipped and makes `complete` false. If none can be read: 404, as `FilesError::NoRoots`.

*Rejected:* searching from the page with `GET /api/files` folder by folder (thousands of requests); an index of the media
folders kept in our database (a second copy of the truth, for a rare job); hashing candidates in the route (the engine does
that check, and reading 200 GB to do it twice helps no one).

### The others that moved with it

A pure function in a new `frontend/src/lib/media/relink.ts`:

- `moveOf(oldPath, newPath)`: drop the path parts both end with. `/media/A/day1/x.mov` to `/media/B/day1/x.mov` gives
  `/media/A` to `/media/B`. A renamed file gives only its folder's change. Nothing in common gives `null`.
- `sameMove(missing, move)`: for every other missing asset whose path lies under the old folder (whole path parts, so `/A`
  does not match `/AB`), the new path to try.

There is no need to ask first whether each candidate exists: the engine answers `path_not_found`.

### API and settings

One new read-only route. No setting, no engine patch, nothing copied from Scarlet.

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

### Task 3. The search

- `crates/cutroom-server/src/files.rs`: `find(roots, &Wanted, limits) -> Result<Found, FilesError>`, with the limits as an
  argument so tests can make them small. `crates/cutroom-server/src/api/files.rs`: the handler, thin, with utoipa docs;
  register it in `crates/cutroom-server/src/api/mod.rs` beside `files::list`. The permit goes into `state.rs`.
- Update `crates/cutroom-server/openapi.json`, then `npm run gen:api` in `frontend/` (the hook "API types match
  openapi.json" checks it).
- Tests first, in `files.rs` with the `tree()` helper (tier `unit`): finds a file three folders down; ignores case; finds a
  renamed file by size and extension but not by size alone; puts the match on both first; never answers a link that leads
  out (`escape/secret.sqlite`); stops at the entry limit with `complete: false`; a link to a parent folder does not loop.
- In `crates/cutroom-server/src/app_tests.rs`: without a session 401; `name=../x` 400; a second search while the permit is
  held 409.

### Task 4. The rules on the page

- Add `frontend/src/lib/media/relink.ts` (`moveOf`, `sameMove`, `nearestFolders(path)`), `findFile` in
  `frontend/src/lib/media/files.ts`, and `relink(asset, path)` in `library.svelte.ts` (returns the reason when refused,
  rather than a toast, because the dialog shows it).
- Tests first (tier `unit`): `frontend/src/lib/media/relink.test.ts` for the cases above, with `/A` against `/AB`, a rename
  only, and Windows paths (`C:\clips\x.mov`), which the desktop app has; `library.test.ts` for `relink` replacing the asset
  in `items` and giving back the message of a 400.

### Task 5. The notice and the dialog

- Add `frontend/src/lib/components/media/FindFileDialog.svelte` (on `Modal.svelte`) and `MissingNotice.svelte`; change
  `MediaBin.svelte`, `MediaRow.svelte`, `MediaDetailsDialog.svelte`; add the focus and visibility reading to `library`.
- Tests first (tier `unit`): `FindFileDialog.test.ts`: a refusal stays in the dialog and the file is still listed as missing;
  `complete: false` shows the note; **Link them too** appears only when `sameMove` gives something, and goes one at a time.
- e2e, new `frontend/e2e/missing-files.spec.ts` (tier `e2e`), with `stack.mediaDir`:
  - in the test's own folder, copy `bars.mp4` and `talk.mp4` to `a/`, import both by path
    (`POST /engine/api/projects/:id/media/import`, as `engine.importMedia` does), put one on the timeline
  - rename `a/` to `b/`, raise `visibilitychange` in the page: both are marked missing
  - **Find**, **Use this file**: the clip on V1 is unchanged (`project.clip('V1')` has the same id and times), then **Link
    them too**: the notice is gone
  - another file picked by hand (`sphere.mp4`) is refused with the engine's words

### Task 6. Documentation

- `docs-site/docs/user-guide/media.md`: a section "When a file is missing".
- `docs-site/docs/operations/troubleshooting.md`: "Files are missing", with the drive that is not mounted.
- `docs-site/docs/api-reference/routes.md`: the new route.

## Security and privacy

- Nothing leaves the machine.
- The search answers only what `GET /api/files` could show folder by folder: names, sizes and paths inside the media roots,
  to a signed-in user. The no-links-out rule must hold for it too, and has its own test.
- `name` is compared, never joined to a path.
- The relink goes through the proxy and its guard, not through a new server call, so the media-folder rule keeps one home.
- The walk is bounded in time, entries, depth and number at once, so a signed-in page cannot tie up the server.

## Done when

- Renaming a folder in the media folder, then returning to the page, marks the files as missing within seconds.
- **Find** offers the file in its new place; using it brings back the picture, and the edit is untouched.
- The files that moved with it are linked with one more press.
- A different recording is refused with a reason, and nothing changes.
- With the media folder gone, the page says so instead of listing every file.
- `cargo test -p cutroom-server`, the frontend's `npm run check` and `npm test`, and
  `scripts/e2e.sh e2e/missing-files.spec.ts` pass.

**Needs a person:** a real network folder that is disconnected and connected again, and a search over a large real library
(is 10 seconds enough?).

## Traps

- **Uploads are never "missing".** A test that uploads its file and deletes something proves nothing. Import by path.
- An import can be *cloned* instead of linked when the disk supports it (`mediaStorage: "auto"`), and then moving the
  original breaks nothing. In the e2e stack the media folder is mounted read-only from elsewhere. Check in the test that
  the asset has `storage: "linked"` before moving, or it can pass for the wrong reason.
- A `media.updated` event sent by the engine carries the stored asset, without `missing`. It can wipe the mark from the list
  until the next read. After any such event for an asset now marked missing, read the list again.
- `GET /api/files` for a folder that is gone gives 404; `start` must walk up the old path to one that exists.
- The old path may be a resolved one (`realpath`) and look different from what the user sees in the folder list.
- A file over 64 MB comes back as `ingesting`. "Linked" is the engine's 200, not `ready`.

## Judgement calls for the owner

- **J1. Search at once, or on a press?** *Recommendation:* at once when the dialog opens; it is bounded and is what the user
  came for.
- **J2. Files outside the media folders.** The guard refuses them, rightly. In the desktop app a second drive is then out of
  reach unless `CUTROOM_MEDIA_ROOTS` is set. *Recommendation:* keep the rule; say it in the dialog ("Move it into a media
  folder, or add its folder").
- **J3. Linking a different take on purpose.** The engine refuses it. *Recommendation:* leave it; replacing a clip's source
  is another feature.
