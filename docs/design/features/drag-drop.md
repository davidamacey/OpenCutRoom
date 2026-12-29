# Drag files from your computer onto the page

Size: M\
Depends on: nothing

## Summary

You will be able to drag videos, sound and pictures from your computer's file manager onto an open project. Dropped on
the media panel, or anywhere else in the editor, they are uploaded and join the project. Dropped on a timeline track,
they are uploaded and then placed where you dropped them. Reference videos can be dropped on a style study.

Today files get in only through **Add** and a file dialog. A file dropped on the page makes the browser leave the editor
and open the file instead.

## What exists today

**Ours:**

- Uploading works: `MediaLibrary.upload(files)` (`frontend/src/lib/media/library.svelte.ts:128`) sends files one after
  another through `engine.uploadMedia`; `#add` (:133) shows each under `pending` and reports a failure in a toast.
- `ImportDialog.svelte` calls it from a `FilePicker` with `accept="video/*,audio/*,image/*"`.
- `MediaLibrary` is made inside `MediaBin.svelte:23`, so no other panel can reach it.
- Dragging **inside** the page works: a row of the bin starts a drag with `timeline.beginMediaDrag(asset.id)`
  (`components/media/MediaRow.svelte`), and `components/timeline/TrackLane.svelte` handles `dragover` and `drop` only while
  `controller.mediaDrag` is set. Its comment says "the browser's own drops are left alone".
- `lib/timeline/placeSource.ts` (`dropPlan`, `hoverDrop`, `drop`) and `lib/timeline/placement.ts` (`dropStart`,
  `placeOps`, `trackKindFor`) work out where a dropped file goes, with snapping, and overwrite or insert.
- The desktop app already lets the page handle file drops: `apps/desktop/src-tauri/src/window.rs` calls
  `.disable_drag_drop_handler()`. No Rust change is needed.
- A style study uploads through `Study.upload(files)` (`frontend/src/lib/styles/study.svelte.ts:39`).

**Scarlet's engine** (built source in `engine/.scarlet`)

- `POST /projects/:id/media` (`apps/server/src/routes/media.ts:215`): multipart, one file each. It takes no media folder.
  It answers after the file was probed, so the answer already has `kind`, `duration`, `width` and `height`
  (`apps/server/src/services/ingest.ts`, the `asset = {` block), while `status` is still `ingesting`.
- Our proxy streams multipart bodies through (`crates/cutroom-server/src/proxy.rs`), and the import guard concerns JSON
  bodies that name a path. **Nothing on the server blocks this feature and nothing there changes.**

**Scarlet's page.** `apps/web/src/lib/dropTargets.ts` is framework-free but is **not worth copying**: it is built around
native window drops that give file *paths* (`desktop.onDropFiles`). A browser gives `File` objects through DOM events. Two
of its ideas are used below: targets behind an open dialog do not take drops, and the page shows where a file can go while
one is being dragged.

## Design

### What the user sees

| Where | While dragging files over it | On drop |
| --- | --- | --- |
| Media panel | outline and the words "Drop to add to this project" (or "to <folder>") | upload; into the folder shown |
| Anywhere else in the editor | the media panel is outlined | the same as the media panel |
| A timeline track that can take the file | the drop line at the pointer | upload, then place at that point; Ctrl or Cmd held at the drop inserts |
| A track that cannot take it (sound on a video track) | the pointer says no | nothing |
| **Add media** dialog, open | outline on the upload field | upload, as with **Choose files** |
| An open study on the Styles page | outline and "Drop to add to this study" | `study.upload` |
| Any other dialog, any other page | the pointer says no | nothing; the page does not leave |

Uploads show in the media panel as they do now ("Adding holiday.mp4"). A file waiting to be placed says "Adding
holiday.mp4, then placing it on V1".

A live region (`role="status"`) says "2 files are being added" after a drop. Keyboard users keep **Add**; dragging is never
the only way.

### Telling a file drag from our own

Two pure functions in a new `frontend/src/lib/dnd/files.ts`:

- `carriesFiles(data: DataTransfer | null): boolean`: `data.types` includes `Files`.
- `readDrop(data: DataTransfer): Promise<{ files: File[]; skipped: number; truncated: boolean }>`.

Every handler looks at `controller.mediaDrag` **first**: a drag that began in the bin is not a file drag even when a
browser adds `Files` to it because the row holds an image.

### Folders

A dropped folder arrives as one item. `readDrop` uses
[`DataTransferItem.webkitGetAsEntry()`](https://developer.mozilla.org/en-US/docs/Web/API/DataTransferItem/webkitGetAsEntry).
Two rules from that page are easy to break:

- it can only be read inside the `drop` handler, so take **all** entries and files before the first `await`
- `readEntries` must be called until it returns an empty list; Chromium gives at most 100 entries a call

Bounds: 500 files and 8 levels a drop. Past them the rest is left out and a toast says so. Names that start with a dot are
skipped, as are `Thumbs.db` and `desktop.ini`. Files keep natural name order, so `clip2` comes before `clip10`. Folder
names are not turned into media folders (J2).

### What counts as media

`File.type` is empty for many real recordings (`.mkv`, `.mts`, `.mxf`). A file is left out only when its type is known and
is not `video/`, `audio/` or `image/`. An empty type goes to the engine, whose probe decides and whose refusal is already
shown by name.

### The window guard

In `frontend/src/routes/+layout.svelte`, `<svelte:window ondragover ondrop>`: when `carriesFiles` and the event is not
already handled (`!e.defaultPrevented`), call `preventDefault()`; on `dragover` also set `dropEffect = 'none'`. This is the
documented way to stop the browser from opening a missed file
([MDN, File drag and drop](https://developer.mozilla.org/en-US/docs/Web/API/HTML_Drag_and_Drop_API/File_drag_and_drop)).
Zones sit deeper in the page, so they run first.

### Drop zones

One new component, `frontend/src/lib/components/ui/FileDropZone.svelte`:

```ts
{ label: string; disabled?: boolean; ondrop: (files: File[]) => void; children: Snippet }
```

- `dragenter`/`dragover`: when it carries files and is not disabled, `preventDefault()`, `dropEffect = 'copy'`, show the
  outline and `label`.
- `dragleave`: hide only when `!e.currentTarget.contains(e.relatedTarget)`, as `TrackLane` does; otherwise it flickers over
  every child.
- **Dialogs are DOM children of the panels that open them, so their events bubble here.** When
  `(e.target as Element).closest('dialog')` is inside the zone's own element, ignore the event. The window guard then
  refuses it.
- The overlay has `pointer-events-none`.

Used by the media panel, the upload field in `ImportDialog` and `StudyPanel`. For "anywhere else in the editor",
`Editor.svelte` puts the same handlers on its root element and outlines the media panel through the shared state below.

### One media library per editor

`MediaLibrary` moves into the editor's shared context (`frontend/src/lib/editor/shared.ts`): add `library` to
`provideEditorShared` and an accessor `mediaLibrary()`. `Editor.svelte` makes it; `MediaBin.svelte` reads it and still calls
`library.start()`.

Changes in `library.svelte.ts`:

- `upload(files, folder?: string | null)` returns the assets that arrived. `#add` returns the asset or `undefined`. With a
  folder, call `this.move(asset, folder)` after each file, because the upload route takes no folder. A move that fails
  leaves the file in the project, with the existing toast.
- Two drops in a row must not upload side by side: keep one promise chain in the class, so "one after another" stays true
  over several calls.

### Dropping on a track

1. On `dragover` there is no asset, so there is no length to draw. `DataTransferItem.type` *is* readable then: all items
   known to be sound on a video track, or the reverse, is refused with `dropEffect = 'none'`. Unknown types are allowed.
   Show the insertion line only (`controller.snapLine` at the snapped start), not a ghost of a made-up length.
2. On `drop`, keep an intent: lane id, start in **seconds** (`x / controller.pps`; the zoom can change during the upload),
   whether Ctrl or Cmd was held, and `session.project?.branch`.
3. Upload. When a file has arrived, wait until `mediaState(asset)` (`frontend/src/lib/media/state.ts`) is `ready`, which is
   when the bin lets a file be dragged. Follow `library.items`; do not poll.
4. Place it with a new `placeDropped(controller, { mediaId, laneId, at, insert })` in `placeSource.ts`. It shares its body
   with `dropPlan`: split `dropPlan` so that the asset and the start in seconds are arguments. Do not write the placement
   twice.
5. Several files go one after another, each at the end of the one before, in name order. One that fails leaves no gap.

The intent is dropped, and a toast says "holiday.mp4 is in Media; drag it to the timeline", when the lane is gone or locked,
the mix was changed, the kind does not fit the track, or the file failed. **The file always stays in the project.**

`onbeforeunload` in `Editor.svelte` also asks when `library.pending.length` is not zero: leaving stops the upload.

### API and settings

None. No route, no environment variable, no setting, no engine patch.

## Tasks, in order

### Task 1. Reading a drop

- Add `frontend/src/lib/dnd/files.ts` with `carriesFiles`, `readDrop` and the bounds as named constants.
- Test first: `frontend/src/lib/dnd/files.test.ts` (tier `unit`), with hand-made `DataTransfer` and entry objects:
  - a directory reader that gives 100, 100 and 3 entries yields 203 files (red with one `readEntries` call: 100)
  - entries are all taken before the first await (a fake whose `items` empties after a microtask; red when read lazily)
  - an empty type is kept, `text/plain` is skipped and counted, dotfiles are skipped
  - 501 files give 500 and `truncated: true`; the 9th level is not read
  - `clip2` before `clip10`

### Task 2. The window guard

- Change `frontend/src/routes/+layout.svelte`.
- Test first: `frontend/src/routes/layout.test.ts` (tier `unit`): a `drop` whose `types` holds `Files` is cancelled; one
  with only `text/plain` is not, so text still drops into fields; one already handled is left alone.

### Task 3. The drop zone and the media panel

- Add `FileDropZone.svelte`; move `MediaLibrary` into the shared context; change `upload`; wrap the media panel; add the
  editor-wide handlers.
- Tests first (tier `unit`):
  - `frontend/src/lib/media/library.test.ts`: with a folder, `organizeMedia` is called with `{action: 'move', folder}`
    after the upload; two `upload` calls never have two uploads open at once; a failed upload returns no asset.
  - `frontend/src/lib/components/ui/FileDropZone.test.ts`: a drop from inside a `<dialog>` in the zone does not call
    `ondrop`; `disabled` refuses; moving onto a child does not hide the label.
- e2e, new `frontend/e2e/file-drop.spec.ts` (tier `e2e`): make a `DataTransfer` in the page with `page.evaluateHandle`
  (pass the fixture as base64, build a `File`), then `locator.dispatchEvent('drop', { dataTransfer })`.
  - dropping `card.png` on the panel shows its row; the engine lists the file (`project` fixture)
  - with the folder "Interviews" shown, the file is in that folder
  - dropping on the player adds it too, and the address is still the project's
  - dropping while the details dialog is open adds nothing

### Task 4. The Add dialog and the study

- Use `FileDropZone` round the `FilePicker` in `ImportDialog.svelte` and round `StudyPanel.svelte`. In the study it is
  disabled while `working` or `study.busy`, as its buttons are.
- Test first, in `frontend/e2e/styles.spec.ts` (tier `e2e`): `bars.mp4` dropped on an open study is listed under
  "Reference videos".

### Task 5. A drop on a track

- Change `TrackLane.svelte`, `placeSource.ts`, `controller.svelte.ts` (a thin `dropFiles(laneId, x, files, insert)`).
- Tests first:
  - `frontend/src/lib/timeline/` beside the existing placement tests (tier `unit`): `placeDropped` with a start in seconds
    gives the ops `drop` gives for the same place; an intent whose mix changed places nothing; the second of three files
    failing leaves the third right after the first.
  - `frontend/e2e/file-drop.spec.ts` (tier `e2e`): with the `cut` fixture, drop `sphere.mp4` past the end of V1; the saved
    timeline (`project.clips('V1')`) has it at the dropped time within a frame. A sound file on V1 leaves the timeline as it
    was and the file is still in Media. A bin row still drags onto a track (the existing timeline spec covers this and must
    stay green).

### Task 6. Documentation

- `docs-site/docs/user-guide/media.md`, "Add files": dropping on the panel, folders, the 500 limit.
- `docs-site/docs/user-guide/timeline-and-transcript.md`: dropping files on a track, and Ctrl or Cmd to insert.
- `docs-site/docs/user-guide/styles.md`, "Learn a style from reference videos": step 2 also takes a drop.

## Security and privacy

- Files go to the user's own server through the upload route used today. Nothing else leaves the machine.
- Only what the user dropped is read. `webkitGetAsEntry` cannot reach outside the dropped items.
- File names are untrusted text. They are shown through Svelte's escaping; never `{@html}`.
- Bounded: 500 files, 8 levels, one upload at a time. File size is bounded by the engine's own disk-space check.
- The drop handler never reads `text/uri-list` or `text/html`, so a link dragged from another site makes no request.

## Done when

- A file dropped anywhere in the app never makes the browser leave the page.
- A video dropped on the media panel shows up there and plays; in a folder, it is in that folder.
- A folder of 203 pictures adds all 203.
- A video dropped on V1 at 0:10 starts at 0:10, or at the snap point the line showed. **Undo** takes it off again.
- Dragging from the bin to a track, and dragging text into the chat box, work as before.
- `npm run check`, `npm test` and `npm run build` pass in `frontend/`; `scripts/e2e.sh e2e/file-drop.spec.ts` passes.

**Needs a person:** dragging real files from a real file manager in Chrome, Firefox and Safari, and in the desktop app on
Linux (WebKitGTK). A test makes the `DataTransfer` itself, so it cannot prove what a file manager hands over. Try a folder
of over 100 files and one `.mkv`.

## Traps

- **Green with synthetic events only.** `dispatchEvent` runs the handlers even when `dragover` was never cancelled. A real
  browser sends no `drop` then. Have the test dispatch `dragover` and check `defaultPrevented` too.
- Reading entries after an `await`: works in a test with a fake, gives an empty list in a browser.
- `accept` on the file dialog filters by type; a drop has no such filter. Do not copy that list as the check.
- The lane's `ondrop` must not swallow a file drop when `mediaDrag` is null; the two cases are told apart at the top.
- `library.pending` holds names, so two files with the same name share a label. Keep removing by index, as `#add` does.
- `asset.duration` is there before the file is `ready`. Placing at that moment looks right and then shows a black preview
  until the file is prepared.

## Judgement calls for the owner

- **J1. Place at once or when ready?** Placing when the file is ready keeps today's rule that only a ready file can be put
  on a track, but a long recording appears late. *Recommendation:* wait until ready, and say so on the row.
- **J2. Turn dropped folders into media folders?** *Recommendation:* no for now. All files land in the folder shown. It
  can be added without changing anything here.
- **J3. Upload progress.** The engine client uploads with `fetch`, which reports no progress, so a 20 GB file shows only a
  spinner. Real progress needs `XMLHttpRequest` with our own multipart body. *Recommendation:* leave it out; large footage
  belongs in the media folder, where it is used in place. Make it its own issue if people miss it.
- **J4. Dropping files on the Projects page to start a project.** *Recommendation:* not in this issue; the page guard
  refuses it cleanly.
