# Rename, archive and tidy projects, mixes and queued requests

Size: L\
Depends on: nothing

## Summary

You will be able to rename a project, put a finished one away in an archive and bring it back, rename or delete a mix
(a version of the cut), choose which sound track of a recording is heard, and change or start a request that is still
waiting in the assistant's queue.
Today the page can create, open and delete projects, make and switch mixes, and stop a request. Everything else in
that list has no control. The engine already has a route for each of them; this work is page work only.
A deleted project's way back is a separate plan (`trash-storage`).

## What exists today

`S` is `engine/.scarlet` (Scarlet v0.1.1683, MIT, built by `engine/prepare.sh`). Lines are at our commit `2181242`.

**The engine has every route, and nothing of ours blocks them.** The proxy adds the editor token and lets project,
branch, media and task routes through. `crates/cutroom-server/src/import_guard.rs:27` refuses JSON bodies whose `path`,
`paths`, `folder`, `folders` or `sources` name a file outside the media folders; no body here has those keys. The
settings rule (`import_guard.rs:29`) covers only `/settings`. **No Rust change, no new `/api` route, no engine patch.**

| Wanted | Engine route | Client method (`S packages/shared/src/client.ts`) |
| --- | --- | --- |
| Rename, archive a project | `PATCH /projects/:id` `{name}` or `{archived}` (`S apps/server/src/routes/projects.ts:250`) | `updateProject` :166 |
| Rename a mix | `PATCH /projects/:id/branches/:name` `{name}` (`S .../routes/timeline.ts:185`) | `renameBranch` :492 |
| Delete a mix | `DELETE /projects/:id/branches/:name?branchId=` (`timeline.ts:237`) | `deleteBranch` :498 |
| Choose a sound track | `PUT /media/:mediaId/audio-track` `{audioTrack}` (`S .../routes/media.ts:145`) | `setMediaAudioTrack` :354 |
| Hold a queued request | `POST /tasks/:id/hold` `{on}` (`S .../routes/tasks.ts:278`) | `holdForRewording` :772 |
| Start without waiting | `POST /tasks/:id/start-now` (`tasks.ts:284`) | `startBeforeCalls` :780 |
| Change its words | `POST /tasks/:id/reword` `{text, skillIds}` (`tasks.ts:290`) | `rewordTask` :784 |
| Take it out of the queue | `POST /tasks/:id/cancel?queuedOnly=1` | `cancelTask(id, true)` :754 |

How the engine behaves, as read in its source:

- **Archive.** `archived` is a flag on the project and on `ProjectSummary` (`S packages/shared/src/api.ts:194`).
  `GET /projects` returns archived projects with the rest. Unarchiving resumes imports, transcripts and previews.
- **Rename a mix.** The name is trimmed, 1 to 80 characters, unique whatever the case (409 `branch_exists`). Refused
  with 409 `branch_busy` while a request edits that mix. The main mix can be renamed too: see Traps.
- **Delete a mix.** The last one cannot go (400 `last_branch`). Refused with 409 `branch_busy`, with a sentence written
  for the editor, while a request runs, waits or asks on it, or edits wait for review. `branchId` guards against a
  different mix that took the name (409 `branch_changed`). Deleting the open mix opens `main`, else the first one left.
  **There is no undo and no Trash for a mix.**
- **Sound track.** `audioTrack` is `"all"` or a zero-based number; `0` is stored as absent. `MediaAsset.audioStreams`
  lists the tracks (`S packages/timeline/src/mediaSchema.ts:88`, `:124`), each with `index` and maybe `title`, `language`
  and `channels`. A change clears the transcript, cancels a running transcription, transcribes again and remakes the
  previews (`S apps/server/src/services/audioTrackChange.ts`). Corrected words are kept. 400 `bad_audio_track`, 409
  `media_changed`.
- **Queue.** Hold and reword are refused with 409 `already_started` once a request began and 409 `not_yours` for one the
  engine made itself (`stillWaiting`, `S apps/server/src/services/tasks.ts:1089`). A hold lasts 90 seconds unless renewed (`:1082`).
  Rewording keeps the place in the queue; sending the same words only lets the hold go (`:1128`).
- **Start now is not "jump the queue".** `startBeforeCalls` (`tasks.ts:1111`) only stops the request waiting for your
  calls on a dialogue pass or for files on their way. It still takes its turn after what runs and what is ahead. The
  engine has no route that reorders the queue. The page must not promise one.
- **Why a request waits** is worked out by `queueWaits(tasks, changes)` in `@scarlet/shared`
  (`S packages/shared/src/taskQueue.ts:546`): `question`, `run`, `ahead` with a count, or `review`. Import it.

Ours:

| File | Now |
| --- | --- |
| `frontend/src/routes/+page.svelte` | lists every project by date, archived ones too; delete with `ConfirmDialog` |
| `frontend/src/lib/components/projects/ProjectCard.svelte` | one button, `Delete <name>` |
| `frontend/src/lib/components/projects/NewProjectDialog.svelte` | the name form to reuse |
| `frontend/src/lib/components/projects/Editor.svelte:120` | shows the project's name as the heading |
| `frontend/src/lib/components/mixes/MixesBar.svelte` | one button per mix, a **New mix** menu; writes go through `controller.inTurn` |
| `frontend/src/lib/mixes/mixes.ts` | `MAIN_MIX = 'main'`, `createMix`, `openMix`, `mixLabel` |
| `frontend/src/lib/components/media/MediaDetailsDialog.svelte` | rating, keywords, folder, set aside |
| `frontend/src/lib/media/library.svelte.ts` | `move`, `restore` through `#organize`; follows `media.updated` |
| `frontend/src/lib/chat/messages.ts` | a queued request reads only "Queued", or "Held after repeated failures" |
| `frontend/src/lib/components/chat/MessageList.svelte` | the status line offers **Stop** and **Retry** |

## Design

### Projects page

- `ProjectCard` gets a `Menu` (`components/ui/Menu.svelte`) named `More for <name>` with **Rename**, **Archive** (or
  **Bring back**), in the card's foot. The **Delete** button and its label stay as they are: `frontend/e2e/projects.spec.ts`
  uses them, and one press less matters for a common action.
- `Menu` shows its `label` as text. Give it an optional `iconOnly` prop (icon, `aria-label`, no chevron) instead of
  writing a second menu.
- **Rename** opens a small dialog with the name filled in and selected. `NewProjectDialog` becomes a `NameDialog` with
  `title`, `value`, `confirmLabel`, `maxlength` and `onsubmit`, and the new-project, rename-project and rename-mix
  dialogs all use it. Do not keep a wrapper under the old name.
- **Archive** acts at once, with a toast "Trip archived." and an **Undo** action (`toast.success` takes an action).
- Above the list, a `Segmented` switch **Current** / **Archived (n)**, drawn only when at least one project is archived.
  Archived cards look the same and can be opened.
- The editor's heading (`Editor.svelte:120`) gets a pencil button beside it, **Rename project**, using the same dialog.
  The session follows `project.updated`, so the heading and the tab title change by themselves; check that they do.

### Mixes bar

- After the mix buttons, one `Menu` named **Mix options** for the *open* mix: **Rename**, **Delete**. One menu, not one per
  button: the bar must still fit at 430 px.
- **Rename** is absent for the main mix (see Traps). **Delete** is disabled with the hint "A project needs at least one
  mix" when it is the only one, and absent for the main mix (J2).
- **Delete** asks with `ConfirmDialog`: "Deletes the 9:16 mix and its history. This can't be undone." It sends the
  `branchId` from the list it showed.
- Both go through `change()` in `MixesBar.svelte`, so edits already made are saved first and the selection is cleared when
  the open mix changes. A refusal shows the engine's own sentence: these are written for the editor.

### Sound track of a recording

- In `MediaDetailsDialog`, for an asset whose `audioStreams` has two or more entries, a select **Sound track**: `Track 1`,
  `Track 2 (Sam, English, stereo)`, then **All tracks mixed**. Only the parts the file states are shown; `title` and
  `language` come from the file, so they are plain text, cut at 40 characters.
- Below it: "Changing this transcribes the recording again and remakes its previews. Words you corrected are kept."
- If the asset has a transcript, a change asks first with `ConfirmDialog` (**Change track**). While it saves, the select is
  disabled. The new state arrives with `media.updated`, which `library.svelte.ts` follows.
- An older import may have no `audioStreams` although the file has more tracks. The engine reads them only when a track
  is asked for. Do not probe by guessing: leave the control out (J3).

### Queued requests in the chat

- The status line of a queued request says what it waits for:

| `queueWaits` | Words |
| --- | --- |
| `question` | Waits for your answer to an earlier question |
| `run` | Waits for the request in progress |
| `ahead`, n | Waits behind 1 request / n requests |
| `review` | Waits for you to keep or reject earlier edits |
| none | Starting soon |
| `heldAfterFailures` | Held after repeated failures (as now) |

- **Edit** (pencil) turns the request's bubble into a text box with its words, **Save** and **Cancel**. It is offered when
  the task is `queued`, has no `startedAt` or `resumeRootId`, and `createdBy.type` is `human`.
  While it is open the page holds the request and renews every 30 seconds; it lets go on Save, Cancel, unmount and when
  the page is left. After 5 minutes without typing it stops renewing and says so, with the draft kept.
  409 `already_started` closes the box and says "The assistant has already started on this request."
- **Start without waiting** is offered only when the wait is `review`, or files are on their way, and
  `startsBeforeCalls` is not set. Its hint: "Runs beside the edits you still have to decide. It still takes its turn after
  earlier requests."
- **Stop** on a queued request sends `cancelTask(id, true)`, so a request that started a moment ago is not stopped by
  a button that meant "take it out of the queue". It is then labelled **Remove**.
- Skills: the new words are resolved with `skillIdsFor` as a new message is (`lib/chat/skillMenu.ts`).

### Reused, copied, new

Imported from `@scarlet/shared`: `queueWaits`. Copied: nothing. The hold's timings follow
`S apps/web/src/components/chat/QueueInChat.tsx:186` (`useRewordingHold`), but that is a React hook, so it is written anew
as a small class and credited in one comment line. No outside API is used.

## Tasks

All tests named `*.test.ts` under `frontend/src` are tier `unit`; `frontend/e2e/*.spec.ts` are tier `e2e`
(`scripts/guards/tiers.toml`). No new tier line is needed. Watch each new test fail before writing the code.

1. **`NameDialog`.** Rename `components/projects/NewProjectDialog.svelte` to `NameDialog.svelte` with the props above; use it
   from `routes/+page.svelte`. Test: `NameDialog.test.ts` (starts with the value, trims, will not send an empty or
   unchanged name).
2. **`Menu` `iconOnly`.** Add an `ellipsis` icon to `components/ui/iconRegistry.ts` if there is none. Extend
   `Menu.test.ts`: the trigger has the label as its accessible name and shows no text.
3. **Project list state.** New `lib/projects/projects.ts`: `sortProjects`, `splitArchived`. Test `projects.test.ts`:
   newest first, archived apart, an absent `archived` counts as current.
4. **Projects page.** Card menu, rename, archive with Undo, the switch. Update the card's props to `onrename`, `onarchive`,
   `ondelete`. Test: `ProjectCard.test.ts`. e2e in `projects.spec.ts`: rename a project, reload, the new name is there;
   archive it, it leaves the list, is under **Archived**, and comes back.
5. **Rename in the editor.** `Editor.svelte`. e2e: rename there, the heading and the page title follow without a reload.
6. **Mixes.** `lib/mixes/mixes.ts`: `renameMix`, `deleteMix` (with `branchId`), `canRename`, `canDelete`. `MixesBar.svelte`:
   the menu. Tests in `mixes.test.ts` and `MixesBar.test.ts`: the main mix offers neither; delete sends the `branchId`
   shown; a 409 shows the engine's sentence and reads the list again; edits in the queue are saved first.
   New `frontend/e2e/mixes.spec.ts`: make a 9:16 mix, rename it, reload, delete it, the main cut is open and unchanged.
7. **Sound track.** New `lib/media/audioTracks.ts` (`trackChoices(asset)`, `trackValue(asset)`), a `setAudioTrack` in
   `library.svelte.ts`, the select in `MediaDetailsDialog.svelte`, wired in `MediaBin.svelte`. Tests:
   `audioTracks.test.ts` (names from partial facts, long and odd titles, `audioTrack` absent means the first),
   `MediaDetailsDialog.test.ts` (no control for one track). e2e in `media-bin.spec.ts` with a new small fixture
   `frontend/e2e/fixtures/two-tracks.mp4`; write the ffmpeg command that made it at the top of the test, as
   `sphere.spec.ts` does. Choose track 2, reload, it is still chosen.
8. **Why a request waits.** New `lib/chat/queue.ts` with `waitText(wait)`; `threadEntries` in `messages.ts` takes the
   waits and fills the status. `ChatPanel.svelte` works them out once per change of `store.data`, not per row.
   Tests in `messages.test.ts` for each row of the table.
9. **Edit a waiting request.** New `lib/chat/rewordHold.ts` (hold, renew, release, give up after 5 minutes, take the timer
   functions as arguments so tests need no real time). `ChatStore` gets `hold`, `reword`, `startWithoutWaiting`, `withdraw`.
   `MessageList.svelte` gets the edit state; if the file then holds too much, move the queued row to
   `QueuedRequest.svelte`. Tests: `rewordHold.test.ts` (renews at 30 s; releases once; a hold that lands after closing is
   released; `already_started` ends it), `ChatPanel.test.ts` (edit, save sends the new words and their skills).
10. **e2e for the queue.** New `frontend/e2e/queue.spec.ts` with the engine's task answers stood in for by `page.route`, as
    `styles.spec.ts` does for a study. A real queued task cannot be made without a model: the engine refuses
    `agent: "api"` from a person and a model nobody is signed in to. Check edit, save, remove, and the wait words at
    desktop size and 430 px wide.
11. **Docs** (same change as the behaviour): `docs-site/docs/user-guide/timeline-and-transcript.md` (Mixes),
    `user-guide/media.md` (a section "Choose the sound track"), `user-guide/editing-with-the-assistant.md` (Chat: what a
    waiting request shows, how to change it), `getting-started/first-project.md` (one line on rename and archive).
    `CHANGELOG.md` under Unreleased.

Tasks 1 to 5, 6, 7 and 8 to 10 touch different files and can be four lanes.

## Security and privacy

- Nothing new leaves the machine, except that a changed sound track is transcribed again by whatever transcriber is set up.
- Names, track titles and request text are untrusted text: rendered as text, never `{@html}`.
- Deleting a mix is final, so it always asks. Archive and rename never ask.
- Bounds: project name 200 characters (as the new-project form), mix name 80 (the engine's own), one hold per open box,
  renewals only while the box is open. All calls use the client's existing timeouts.

## Done when

- [ ] A project can be renamed from its card and from the editor, and the name survives a reload.
- [ ] An archived project is not in the current list, is one press away, and comes back complete.
- [ ] A mix can be renamed and deleted; the main mix cannot; an engine refusal is shown in its own words.
- [ ] A recording with two tracks plays, draws its waveform and is transcribed from the chosen one.
- [ ] A waiting request says why it waits, can be changed in place, and does not start while its words are open.
- [ ] `npm run check`, `npm test`, `npm run build`, the hooks and `scripts/e2e.sh` pass.
- **Needs a person:** listen to a real two-microphone recording after switching tracks.
- **Needs a real model:** two requests in a row; change the second while the first runs; confirm it runs with the new words.

## Traps

- **T1. `main` is a name with meaning.** `MAIN_MIX` is matched by name in `mixes.ts`, new mixes are cut from it, and the
  engine falls back to `main` when the open mix is deleted. Renaming it breaks **New mix**. That is why it has no Rename.
- **T2. The list can be older than the mix.** Always send `branchId`. `Branch` carries it; `MixesBar.svelte` keeps the field
  through `mergeMixes`, but the stand-in mix used before the first save has none: hide the menu then.
- **T3. A deleted open mix changes the timeline under the editor.** Go through `controller.inTurn`, as switching does.
- **T4. `#/` in mix names.** `renameBranch` encodes the current name in the address. Do not build the address by hand.
- **T5. `Queued` tasks of other mixes.** Pass `queueWaits` the whole project's tasks and changes, not the filtered thread,
  or "waits behind" is wrong.
- **T6. A forgotten hold blocks the queue** for up to 90 seconds and everything behind it. Release on unmount.
- **T7. Both a socket event and the answer update a task.** Applying one twice is safe (`applyChatEvent`); do not add a
  second copy of the task.
- **T8. The Make a video box and the project's page read `GET /projects` too.** Check `ProjectStyle.svelte:26`: its project
  list should show archived projects last, or not at all (J1).

## Judgement calls for the owner

- **J1. Do archived projects show in the Styles page's project list?** Recommendation: no.
- **J2. May the main mix be deleted when others exist?** The engine allows it. Recommendation: no, it is the cut the others
  are made from.
- **J3. Older recordings without a track list.** Recommendation: leave the control out and say in the docs that adding the
  file again shows its tracks. An engine patch that reads them again is possible later.
- **J4. Reordering the queue.** The engine has none. Recommendation: leave it out; removing and sending again does it.
