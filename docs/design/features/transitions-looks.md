# Add your own transitions, and remove colour looks you no longer want

Size: S\
Depends on: nothing

## Summary

You will be able to add a transition of your own (a light leak, a film burn, a wipe) from a video file, see how it plays
before you use it, and remove it again. You will also be able to remove a colour look (a LUT file) you once added.
Today you can add a colour look but never take one away, so the list only grows. Transitions of your own already show in
the list and play when the engine has them, but the page has no way to add one or remove one.
Before anything is removed, the page tells you which clips of the open project use it.

Checked on 2026-12-29 against `main` after 0.5.0. Paths marked S are in Scarlet's source (`engine/.scarlet/`, made by
`engine/prepare.sh`); all others are ours. Nothing was run.

"Colour look" here is a LUT: a `.cube` or `.3dl` file. "Transition pack" is Scarlet's name for one imported transition
video. A pack is **one** transition, not a set; on the page say "your transitions", never "pack".

## What exists today

### The engine: everything (S)

- **Transitions**, `apps/server/src/routes/transitions.ts`: `GET /transitions`; `POST /transitions/import` as multipart
  with `file`, and optionally `name` and `mode`; `DELETE /transitions/:id`; `GET /transitions/:id/media`.
- Rules, `apps/server/src/services/transitions.ts`: `.mov .mp4 .m4v .webm .mkv .avi`, at most 200 MB (`:19-20`); length held
  between 0.1 and 10 s, 0.8 s when unknown (`:72`); the way it is laid over the cut is found from the file (`:61-65`):

| Mode | What it is | Chosen when |
| --- | --- | --- |
| `alpha` | a picture with see-through parts, laid on top | the file has transparency |
| `luma` | black and white: white shows the next clip | the name has matte, mask, luma, wipe or alpha in it |
| `screen` | light on black, added to the picture | anything else |

- **Looks**, `apps/server/src/routes/luts.ts`: `GET /luts`, `POST /luts/import`, `DELETE /luts/:id`. At most 64 MB. The
  same file under the same name gives the saved one back (`services/luts.ts:93-97`).
- Client methods, `packages/shared/src/client.ts:896-919`: `importTransitionPack(file, { name, mode })`,
  `deleteTransitionPack(id)`, `transitionPackMediaUrl(id)`, `deleteLut(id)`.
- **Removing checks nothing.** Both deletes take the file away at once, with no undo. Afterwards:
  - a clip with a missing transition plays as a straight cut (S `packages/render/src/graph.ts:427-429`, a warning only);
  - a clip with a missing look plays without it;
  - a backup of any project that used it in **any saved version**, old ones included, is refused
    (`services/backupAssets.ts:42-43` and `:57`), see the plan `project-backup`.
- Both lists belong to the whole library: every project and style shares them.
- No event says that a list changed.

### Ours

- `frontend/src/lib/inspector/inspector.svelte.ts`: the engine type (`:29-30`), `luts` and `packs` (`:35-36`),
  `loadLibrary` (`:106-114`), `importLut` (`:129-137`).
- `components/inspector/TransitionSection.svelte:98-111`: the select already lists `inspector.packs`, and shows the saved
  name when one is missing.
- `components/inspector/LookGroup.svelte:173-193`: the LUT select and "Add a LUT file". A missing look is shown by its
  file name (`:185-187`).
- `components/ConfirmDialog.svelte` takes `items`, the names of what the action also touches.
- **Nothing blocks the calls:** the proxy streams a multipart body through (`crates/cutroom-server/src/proxy.rs:94`), and a
  `DELETE` has no body for the import guard to read. No server change is needed.

## Design

### Where it goes

Adding stays where you use it, in the Clip panel. Looking after the lists needs room, so it gets a small dialog, opened
from both places.

| Option | Verdict |
| --- | --- |
| A dialog **Looks and transitions**, opened from the two sections | chosen: room for names and pictures, one component for both kinds |
| A bin button beside each select | rejected: a select cannot hold a button per row, and one for "the chosen one" is easily pressed when you mean "take it off this clip" |
| The Styles page | rejected: you would have to leave the project, and lose the list of clips that use it |

### What the user sees

**Transition section:**

- Under the select, a file button **Add a transition** (`label` with `btn-sm file-target`, as "Add a LUT file" is), taking
  the six kinds of file. After adding: a toast "Added Light leak 4", and the transition is **put on the selected clip**:
  that is why the person was there. One undo takes it off.
- A `btn-sm` **Manage** opens the dialog.
- When the clip has a transition of your own, one line says how it is laid over: "Light added to the picture", "A
  see-through picture on top", or "A black-and-white wipe".

**Look group:** a `btn-sm` **Manage** beside "Add a LUT file". Adding a look also puts it on the clip (J1).

**Dialog "Looks and transitions"** (`Modal`), two parts:

- **Your transitions:** each row has a small `<video>` (muted, plays while the pointer is over it or it has the focus, and
  on a press), the name, the length, the way it is laid over, and **Remove**.
- **Your colour looks:** the name, the file's kind, and **Remove**.
- Empty: "None yet. Add one from a clip's Transition or Colour section."

**Removing** opens `ConfirmDialog`:

- Used here: "3 clips in this project use Light leak 4. They will play as a straight cut." with the clips as items (name and
  time, at most 10, then "and 5 more").
- Not used here: "No clip in this project uses it."
- Always: "Other projects and older versions are not checked. This cannot be undone, and a project that used it can no
  longer be backed up until you add the file again." (Leave out the last part until project backups exist.)
- The clips are **not** changed: the timeline keeps the name, and the select shows it as missing. Removing it from the
  clips too would be a second, undoable edit mixed with one that cannot be undone.

A file added again gets a **new id**, so old clips do not find it. The words above must not promise that they do.

### Finding the clips

A pure function over the timeline shown and its compound clips: `usesOf(timeline, { lut: path } | { pack: id })`. A look is
an effect of type `lut` whose `params.file` is the look's `path` (not its id: see `LookGroup.svelte:177-184`). A transition is
`transitionIn.packId`. Adjustment clips carry looks too.

## Tasks

Standards for every task: Svelte 5 runes, TypeScript; `npm run check`, Vitest, knip, the design-rule scan; hooks on the
touched files. A test is written first and seen to fail. No Rust, no engine patch, no contract change.

### 1. `lib/inspector/library.ts`

- `usesOf`, `modeWords(mode)`, `removalWords(uses, kind)`, `TRANSITION_FILES` (the `accept` text).
- Tests (unit, `library.test.ts`): a look on a clip, on an adjustment clip and inside a compound clip are all found; an
  effect that is switched off still counts; a look with the same *name* and another path does not; 12 uses become 10 and "and
  2 more".

### 2. The inspector's state

- `inspector.svelte.ts`: widen the engine type with `'importTransitionPack' | 'deleteTransitionPack' | 'deleteLut' |
  'transitionPackMediaUrl'`; add `importPack(file)`, `removePack(id)`, `removeLut(id)`, and `adding` (true while a file is on
  its way: 200 MB over Wi-Fi takes a while, and a second press must do nothing).
- Check size and extension before sending, with the engine's limits and words. The engine checks again.
- A remove that answers 404 counts as removed: another tab was faster. Read the list again after every change.
- Tests (unit): the list has the new one first; a file over 200 MB is refused without a call; a failed remove leaves the
  list and shows the engine's sentence.

### 3. The two sections

- `TransitionSection.svelte`, `LookGroup.svelte`. The new transition goes on the clip through the function `choose`
  already uses, with the pack's own length and mode.
- If the clip was changed or deselected during the upload, only add it to the list, and say so.
- Tests (unit, `ClipInspector.test.ts`; its fake engine at `:19-30` needs the new functions): adding puts it on the clip with
  one saved edit; with another clip selected meanwhile, nothing is put anywhere.

### 4. The dialog

- `components/inspector/LibraryDialog.svelte`. Videos `preload="none"`, `muted`, `playsinline`, and with a name for screen
  readers. Do not play all at once.
- A `screen` transition is shown on black, an `alpha` one on a chequered or grey ground. Browsers do not play ProRes
  `.mov`, the most common kind with transparency: on an `error` event show "This file can't be shown here. It still works in
  the video.", not an empty box.
- Tests (unit): remove asks first and names the clips; cancel calls nothing; the fallback line.

### 5. Browser test (e2e)

- `frontend/e2e/looks-transitions.spec.ts`. A one-second `.mp4` as fixture: look at how `e2e/fixtures` are made and make it
  the same way. Add it on the second clip, see it chosen, play over the cut; open Manage, remove it, read the clip's name in
  the question, confirm; the select still shows the name. Then add and remove a small `.cube`. Desktop size and 430 px.
- Compare one frame from the engine in the middle of the cut before and after the transition is set: it must differ.
  Otherwise the test shows only that a select changed.

### 6. Docs

- `docs-site/docs/user-guide/timeline-and-transcript.md` (transitions: kinds of file, the three ways, 200 MB, 0.1 to 10 s),
  `colour.md` (adding and removing a look, what happens to clips that use it), `getting-started/comparison.mdx` if it says
  we lack either.

## Security and privacy

- Nothing leaves the machine. The files go from the browser to the engine.
- The file is untrusted. The engine names it itself, checks the extension, probes it, and keeps it in its own folder
  (S `services/transitions.ts:25-35`). The page sends the multipart form only: never the `{ path }` form, which reads files on
  the server.
- Names from files are shown as text, never as HTML.
- Bounds: 200 MB and 64 MB, checked on both sides; 120 characters for a name (the engine cuts it).

## Done when

1. A light leak downloaded from a stock site (`.mp4`), one with transparency (`.mov`) and a black-and-white wipe are each
   added, used, and **seen in an exported film**.
2. After removing one, its clip plays as a straight cut and still shows the name in the select; a project that never used
   it is unchanged.
3. A colour look can be removed; the clip that used it plays without it.
4. All of it works with the keyboard and at 430 px.
5. Both hook stages and `scripts/e2e.sh` pass on the merged tree.

**Needs a person:** 1, by eye. The guess of the mode is by name and can be wrong (J2).

## Traps

- **The name is not the file.** The select matches looks by `path` and transitions by `id`; the uses must be found the same
  way, or the dialog says "no clip uses it" and is wrong.
- `inspector.timeline.base` is the timeline shown. With a compound clip opened, it may be the small one inside: count over
  the whole video (look at how `timeline/compound.ts` gets at the parent), or the sentence is wrong.
- A preview made before the removal is still in the engine's store and shows the transition a little longer. Move the
  playhead and look again before calling it a bug.
- After removing, two rows can have the same name in the select: the missing one and one added again. Mark the missing one
  "(removed)", in the select's own fallback option (`TransitionSection.svelte:108-110`, `LookGroup.svelte:185-187`).
- The fake engine in `ClipInspector.test.ts` answers whatever it is told. Only the browser test shows that the multipart
  form passes the proxy.

## Judgement calls for the owner

- **J1. Put a new look or transition on the selected clip at once?** Recommended: yes for both. Today a new look only joins
  the list; people then choose it a second time.
- **J2. Let the user change the mode when the guess is wrong?** Recommended: yes, small: a select **Laid over as** under the
  transition, saved on the clip (`pack.mode` is already part of the clip's transition, `TransitionSection.svelte:69-77`). It
  needs no change to the saved file.
- **J3. Remove it from the clips as well?** Recommended: no, as reasoned above.
- **J4. Look for uses in all projects before removing?** Recommended: no. It means reading every version of every project;
  the sentence in the question is honest and cheap.
