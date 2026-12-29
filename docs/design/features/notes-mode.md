# Take notes while you watch raw footage

Size: M\
Depends on: nothing

## Summary

Watch a recording in the source monitor and write down what you notice: "best take", "too loud here", "use this for the
opening". Each note is kept at its moment in the file. Playback goes on while you type or speak.

Nothing is edited when you write a note. The next time you ask the assistant for an edit, it reads your notes on every
file and works from them.

A **Notes** tab lists the notes of the open file. Press one to go to its moment, change its words, or take it off. Today
there is no way to do this in our page, although the editing engine already stores notes and gives them to the assistant.

## What exists today

Checked at our `main` after 0.5.0, engine pin `v0.1.1683`. Paths starting `S/` are in `engine/.scarlet/`; `lib/` is
`frontend/src/lib/`.

**The engine has all of it.** No Rust and no engine patch is needed.

| Part | Where | What |
| --- | --- | --- |
| Make | `POST /projects/:id/notes`, `S/apps/server/src/routes/notes.ts:76`; `CreateNoteRequest` `S/packages/shared/src/changes.ts:234` | `{mediaId, time, end?, text, voiceTranscript?}`; `time` and `end` are seconds **in the file** |
| Rules for a file's note | `validateSourceNote`, `S/apps/server/src/services/notes.ts:34` | the file must be in the project (`unknown_media`); `assignTo` is refused |
| List | `GET /projects/:id/notes?state=open`, `routes/notes.ts:139` | newest first; also holds notes on the timeline, which have no `mediaId` |
| Change | `PATCH /projects/:id/notes/:noteId`, `routes/notes.ts:147` | `{text?, state?}`. A file's note can't be `resolved` or `in_progress` (`note_on_file_resolved`); it is taken off with `dismissed` and put back with `open` |
| Live updates | event `note.updated` with the whole note, `S/packages/shared/src/wsEvents.ts:65` | arrives on the project's subscription, which `lib/engine/events.svelte.ts` already holds |
| Client | `S/packages/shared/src/client.ts:659-678` | `createNote`, `notes`, `updateNote` |
| The note's shape | `Note`, `S/packages/timeline/src/changeSchema.ts:266` | |

**Every open note on a file goes into every request**, with no action by the user: `S/apps/server/src/services/taskPrompts.ts:317`
selects them and `fileNotesSection` (`S/packages/mcp/src/prompt.ts:1454`) writes them under the file's name, "at 12.40 s:
...". They hold until taken off. This is what makes the feature useful, and what makes the privacy line below necessary.

`cutroom-mcp` builds Scarlet's MCP server, so the assistant's own note tools are there too.

**Nothing of ours blocks it:** the bodies are JSON without a key the import guard checks
(`crates/cutroom-server/src/import_guard.rs:27`).

**Ours has no notes at all** (`lib/chat/chatState.ts:60` passes `notes: []` to the thread builder). To reuse:

- `lib/components/player/SourceMonitor.svelte`: where raw footage is watched; the bar of the in and out marks
  (:148-156); it plays on whatever has the focus, unless the programme takes over.
- `lib/editor/source.svelte.ts`: the file's clock. `time` moves only a few times a second; the private `#read()` (:85)
  gets the exact time from the element. `cue`, `seek`, `marksOf`.
- `lib/components/projects/Editor.svelte:55-62` the side tabs and `:167-173` their panels, all kept mounted.
- `lib/components/chat/DictateButton.svelte`, `lib/dictation/keys.ts` (the pattern for one more key), `toast` with an
  action, `EmptyState`, `ErrorState`, `Icon`, `formatTime`, `plural`.

**Scarlet's page** (`S/apps/web/src/pages/simple/NotesMode.tsx`) is React: port, don't copy. `notesByFile` (:10) is a
small pure function worth porting with credit. Its Notes mode takes over the page, replacing the chat. Ours is a tab: our
source monitor is already a place of its own, and hiding the chat would be a second meaning for the same area (J1).

## Design

### What the user sees

**Notes tab** in the side panel, after Transcript. It is there when a video or sound file is open in the source monitor,
or the project has any note; its count is the number of open notes. While it is the open tab it never disappears.

With a file open:

1. A line: "Notes on *interview.mp4*. Nothing is edited now. The assistant reads your notes with every request."
2. The list, in the order of the file. Each row: time (or "0:12 to 0:15"), the words, and on hover or focus **Edit** and
   **Remove**. Pressing time or words moves the source monitor there. The last note before the playhead is highlighted.
3. The box, at the foot: "What do you notice?", with the microphone and **Save note**. Above it, a chip with the time the
   note will get.

With no file open: every file that has notes, with its count; pressing one opens it in the source monitor. With none:
"Open a file from Media, play it, and write down what you notice."

**The time of a note** is the moment the first character is typed, or dictation starts, not the moment it is saved. The
chip shows it from then on. **Set to now** on the chip moves it to the playhead. If the user empties the box, the time is
forgotten.

**A range:** when both an in and an out mark are set on the file, a switch chip offers "Whole marked range 0:12 to 0:15".
It is off by default, so marks left from picking a shot don't silently stretch every note.

**Saving:** Enter saves, Shift+Enter makes a new line. The box empties, keeps the focus, and playback is untouched. The
note shows in the list from the engine's answer. If it fails, the words and the time stay in the box with the reason.

**Escape** in the box returns the focus to the player, so Space plays and pauses again. It keeps the words.

**Edit** turns the row into a box with **Save** and **Cancel**; empty text can't be saved. **Remove** takes the note off
at once, with a toast "Note removed" and **Undo**.

**Key:** Alt+N opens the tab and puts the focus in the box, when a file is open in the source monitor.

**Elsewhere:**

- Thin ticks on the source monitor at each note, in the same bar area as the marks, for looking at only.
- In **Media**, a small count beside the file's length: `2 notes`.
- In the **Assistant** tab, beside the "At 0:07" chip, a chip "3 notes on your footage" with the title "Sent to the model
  with this request". Pressing it opens the Notes tab. This is the privacy notice at the place where the sending happens.

### Data flow

```text
first character -> at = source.now()
Enter -> engine.createNote(projectId, {mediaId, time: at, end?, text, voiceTranscript?})
      -> note.updated (also from the assistant, or another window) -> NotesStore, by id
open project -> engine.notes(projectId, 'open') -> only those with a mediaId
project.subscribed (after a lost connection) -> read again
```

```ts
// lib/notes/notes.svelte.ts : one per editor
export class NotesStore {
  /** Open notes on raw files. */
  notes = $state.raw<readonly Note[]>([]);
  error = $state<string | null>(null);
  readonly byFile = $derived(notesByFile(this.notes));       // each list by time
  constructor(session: EditorSession) {}
  start(): () => void;                                       // reads, then follows the events
  add(note: { mediaId: string; time: number; end?: number; text: string }): Promise<void>;
  reword(id: string, text: string): Promise<void>;
  remove(id: string): Promise<void>;                         // state 'dismissed', toast with Undo -> 'open'
}
```

The store holds the engine's records only; nothing goes to our own database. A note is sent without `version` or
`clipIds`: the engine fills what it needs.

No `/api` route, setting or database change; `openapi.json` must not change.

## Tasks, in order

Standards that apply: Svelte 5 runes and TypeScript, existing parts first, docs with behaviour. Checked by
`npm run check`, `npm test`, the lint hooks and knip. New tests fall under tiers `unit` and `e2e` as they are;
`scripts/guards/tiers.toml` does not change. See each test fail first.

### 1. The store

- **Add** `lib/notes/byFile.ts` (`notesByFile`, `lastBefore(notes, time)`), with
  the credit line ``// From Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors): `notesByFile` of apps/web/src/pages/simple/NotesMode.tsx at v0.1.1683.``
- **Add** `lib/notes/notes.svelte.ts`. Events that arrive while the first read runs are applied on top of it, as
  `ChatStore.load` does with `#pending` (`lib/chat/chatStore.svelte.ts:69-92`).
- **Change** `Editor.svelte`: make it, start and stop it with the others, hand it out through context with a
  `provideNotes` and `notesStore` pair in the store's own file, as `lib/review/review.svelte.ts` does.
- **Test (unit)** `lib/notes/notes.test.ts`: a timeline note (no `mediaId`) is not listed; an event during the read is
  not lost and not doubled; `dismissed` takes a note off the list, `open` puts it back; another project's event is
  ignored; a reconnect reads again; a failed read shows an error and keeps the old list.

### 2. The exact time

- **Change** `lib/editor/source.svelte.ts`: `now(): number`, which reads the element's clock and answers it. `markIn` and
  `markOut` use the same read.
- **Test (unit)** extend `source.test.ts`: with a clock at 12.34 while `time` is 12.1, `now()` is 12.34.

### 3. The panel

- **Add** `lib/notes/draft.svelte.ts`: words, time, whole-range switch; rules only, no engine calls.
- **Add** `lib/components/notes/NotesPanel.svelte`, `NoteRow.svelte`.
- **Change** `Editor.svelte`: tab and panel. The panel stays mounted, so a half-written note survives a change of tab.
  The draft belongs to its file: opening another file keeps the first one's draft and shows the second's.
- The box: `maxlength="4000"`; Enter ignores `isComposing` and `keyCode === 229` exactly as `Composer.svelte:105` does.
- `<DictateButton {box} onstart=... bind:active />` without `main`: Alt+V belongs to the chat box unless the notes box has
  the focus, which the button already handles. `onstart` stamps the time. Saving is off while `active`.
- **Test (unit)** `lib/notes/draft.test.ts` (time set by the first character and kept; cleared when emptied; the range
  only when switched on, and dropped when the marks go) and `lib/components/notes/NotesPanel.test.ts` (Enter saves once
  with the first character's time though the clock has moved; a failed save keeps words and time; the Enter that ends a
  Japanese composition saves nothing; words with markup show as text; Remove then Undo sends `dismissed`, then `open`).

### 4. The key

- **Add** `lib/notes/keys.ts`: `NOTE_SHORTCUT = { id: 'takeNote', keys: ['alt+n'], label: 'Write a note on the open file', group: 'Marks and placing' }`,
  matched as `lib/dictation/keys.ts` does, and in `ALL` of `lib/timeline/shortcutGroups.ts`. N alone is snapping; Alt
  must be part of the match.
- `lib/timeline/userGuide.test.ts` goes red until the guide's key table has the row, last of the "Marks and placing" rows
  and before S: same commit.
- **Test (unit)** in the panel's test: Alt+N focuses the box; with no file open it does nothing; in a text field it does
  nothing.

### 5. Ticks, counts and the chat's chip

- **Change** `SourceMonitor.svelte` (ticks: `pointer-events-none`, `aria-hidden`, at `time / length`),
  `components/media/MediaRow.svelte` (count), `components/chat/ChatPanel.svelte` (chip).
- **Change** `components/ui/iconRegistry.ts`: `sticky-note`.
- **Test (unit)** extend `ChatPanel.test.ts` (the chip shows with notes and not without) and `SourceMonitor.test.ts` (a
  tick at a quarter of the bar for a note at a quarter of the file; none while the length is unknown).

### 6. End to end

- **Add** `frontend/e2e/notes.spec.ts` (tier `e2e`), against the real engine: upload `talk.mp4`; open it; Alt+N; play;
  type; Enter; the row's time is within half a second of the clock when typing began; the video still plays;
  `GET /engine/api/projects/:id/notes?state=open` has the note with `mediaId`; the timeline's version has not changed.
  Reload: the note is still there. Press it: the source monitor is at its time. Remove, Undo, Remove: the engine says
  `dismissed`.
- **Extend** `live-assistant.spec.ts` (`E2E_ASSISTANT=1`): a note "Start the video here" at 2 s, then "Make a cut from my
  notes"; the first clip starts at 2 s, give or take half a second.

### 7. Documentation

- `docs-site/docs/user-guide/media.md`: a section **Notes on a file**.
- `docs-site/docs/user-guide/editing-with-the-assistant.md`: in **What the assistant knows about your files** that notes
  go with every request until removed; and a sentence under **What leaves your computer**.
- `docs-site/docs/user-guide/timeline-and-transcript.md`: the row for Alt+N.
- `CHANGELOG.md` and `docs/design/08_handoff.md` are the coordinator's.

## Security and privacy

- **What leaves the machine:** writing a note sends nothing out. **Every later request sends all open notes on all files
  of the project** to that request's model, whatever the request is about; the engine does this and it can't be switched
  off. Hence the chip beside the message box, the sentence in the panel and the guide.
- **Speech** goes to the user's own server and is deleted once read, as with all dictation.
- **Untrusted input:** another window or the assistant can write notes too. Show words as text only. The assistant reads
  them as the editor's own words, so do not fill notes from transcripts, file names or library captions.
- **Keys:** none.
- **Bounds:** 4,000 characters a note on our side (the engine sets none). Show the engine's error text, not a status
  number. The engine's list has no pages: that is fine for hand-written notes, but add no feature that makes them in
  bulk.

## Done when

- [ ] A note can be written while the file plays, and playback never stops for it.
- [ ] Its time is where typing began; its range is the marked one only when asked for.
- [ ] Notes survive a reload and show in a second window without one.
- [ ] A note can be reworded, removed and brought back.
- [ ] No note changes the timeline or makes an entry in Review.
- [ ] The chat says that notes go with the request, and how many.
- [ ] It works by keyboard alone: Alt+N, type, Enter, Escape, Space.
- [ ] `npm run check`, `npm test`, knip and the e2e spec pass; `openapi.json` is unchanged.

**Needs a real model:** that an edit follows the notes. **Needs a person:** a real session of 20 minutes of footage, to
see whether stamping at the first character feels right, and speaking notes while the file's own sound plays (the
microphone hears the speakers: headphones, or see J3).

## Traps

- **Looks done, is not:** a note saved with the timeline's playhead. In the source monitor the playhead is elsewhere, and
  both are plausible numbers. The test must use a file time that is not on the timeline.
- **A note without `mediaId`** is a note on the cut: another feature, that the assistant treats differently.
- **`session.source.time`** is late by up to a quarter of a second while playing: use `now()`.
- **Two monitors side by side:** the source stops when the programme gets the keys (`SourceMonitor.svelte:44`). Focus in
  the notes box must not count as a press on the programme.
- **`resolved`** is refused for a file's note. Remove is `dismissed`.
- **`updateNote` accepts empty text.** The page must not send it.
- **The list is newest first** from the engine, and by file time in ours.
- **Notes on a file that was removed** from the project may still be listed: show them as "a file no longer in this
  project" with Remove, rather than dropping them, since the assistant still gets them.
- The side tabs wrap at narrow widths; check the panel at the smallest three-column width with all seven tabs.

## Judgement calls for the owner

- **J1. A tab, or a mode that takes over the page** as in Scarlet? **Recommended:** a tab. It reuses our source monitor,
  and the chat stays one press away.
- **J2. "Send this note as an edit now"** on a row. The engine can (`fromNoteId`, `S/packages/shared/src/tasks.ts:740`:
  makes the request and takes the note off in one step). **Recommended:** a small follow-up. It needs the chat's model
  choice and its errors in a second place, and the user can type the same in the chat.
- **J3. Pause playback while dictating a note?** The recording would otherwise hear the footage. **Recommended:** keep
  playing, as with typing, and say "use headphones" in the guide. Browsers' echo cancellation is asked for already
  (`lib/dictation/recorder.svelte.ts:59`), but can't be relied on.
- **J4. Leave notes out of a single request?** The engine has no such switch. **Recommended:** no; removing a note is the
  way, and the chip makes them visible.
