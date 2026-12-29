# Watch in full screen, and see the other takes of a cut line

Size: M\
Depends on: nothing

## Summary

Two tools for judging a cut.

**Full screen:** a button under the player, and a key, that fill the screen with the picture. Play, step and Before/After
keep working; the controls fade away while it plays. Edits are held off, so nothing changes that you cannot see.

**Other takes:** when the assistant cut a line you said more than once, its card in **Review** lists the other times you
said it, what was said, and where each one plays in the video now, or that it was cut. You can watch each one.

Today the player has no full screen of its own, and a cut line's card shows only how many seconds went.

## What exists today

Checked at our `main` after 0.5.0, engine pin `v0.1.1683`. Paths starting `S/` are in `engine/.scarlet/`; `lib/` is
`frontend/src/lib/`.

### Full screen

- **Ours:** nothing. No file in `frontend/src` calls `requestFullscreen`. Only the source monitor has a full-screen
  button, because it uses the browser's own video controls (`lib/components/player/SourceMonitor.svelte:128`).
- `lib/components/player/Player.svelte:102`: one `section` named **Player** holds the stage (:104), the transport row
  (:165) and the meters and scopes (:234). Before/After and the source monitor lie on the stage (:157-161).
- `lib/components/timeline/Timeline.svelte`, `onkeydown`: the timeline's keys work wherever the focus is. It already
  refuses them during Before/After: "an edit now would land on a cut the editor cannot see". Full screen needs the same.
- `lib/components/multicam/MulticamPanel.svelte:41`: 1 to 9 cut to a camera, from a listener of its own.
- `lib/components/Toasts.svelte`: a popover, so it is drawn in the top layer and still shows over a full-screen element.
- **Scarlet's page** (`S/apps/web/src/pages/WatchPage.tsx:822-885`): a 2 s idle timer, follows `fullscreenchange`, falls
  back to filling the window where the browser has no full screen, leaves when the message box gets the focus.

### Other takes

- **The engine has the route:** `GET /projects/:projectId/media/:mediaId/retakes?from=&to=`
  (`S/apps/server/src/routes/media.ts:773`), client `engine.retakes(projectId, mediaId, from, to)`
  (`S/packages/shared/src/client.ts:421`). Answers `{groups: [{score, takes: [{start, end, text}]}]}`
  (`S/packages/shared/src/api.ts:827`) in seconds of the file, from its transcript, comparing lines up to 90 s apart.
  Without a transcript it answers no groups. It uses no model and costs nothing. The proxy lets it through.
- **Scarlet's page** shows them on calls that wait for a decision (`S/apps/web/src/components/review/OtherTakes.tsx`),
  as a list only. The lookup, `S/apps/web/src/components/review/retakeLookup.ts`, is framework-free: `cutSource` finds
  which recording a cut removed and which seconds of it; `otherTakes` picks the group and says where each take plays. Its
  only import that is not a package is `../../lib/transcriptMap`, which we already have, copied, as
  `lib/transcript/transcriptMap.ts`.
- **Ours:** `lib/components/review/ReviewCard.svelte:87` says "Removes 4.2 s" when `item.removed` is set.
  `lib/review/compare.ts:54-70`: `removed` is on the clock **before** the cut. `lib/review/review.svelte.ts:197-212`
  (`play`) already finds and reads the version before. `lib/transcript/restore.ts` puts cut words back from the
  transcript.
- **A name clash:** "Takes" already means generated versions of a clip here (`lib/components/takes/TakeSwitcher.svelte`).
  The new part is always **Other takes** of a line, and its files are named `otherTakes`, never `takes`.

## Design

### A. Full screen

**Button** at the end of the transport row: **Full screen**, in it **Exit full screen** (icons `maximize`, `minimize`).
It works while Before/After or the source monitor is open too, so it is not disabled by `covered`.

**Key:** Ctrl+Shift+F, after Final Cut's Shift+Command+F for "Play Full Screen"
([Apple's list](https://support.apple.com/guide/final-cut-pro/keyboard-shortcuts-ver90ba5929/mac)). Ours only opens and
closes; it does not start playing. F and Shift+F stay match frame.

**What fills the screen** is the `section`: the stage grows, the transport row stays below it as a row of its own, and
meters and scopes are hidden. Nothing lies over the picture, so the browser's controls of the source monitor and
Before/After's own bar stay reachable. Two monitors side by side stay side by side.

**Fading:** while playing, 2 s without pointer movement or a key hides the row (`opacity-0`, its space stays) and the
pointer. Movement, a key, focus inside the row, or pausing brings them back.

**Leaving:** Escape, the button, the key, or anything that puts the focus into a text field outside the player. Starting
to dictate leaves it too, since the message box is behind it.

**Keys in full screen:** all of the player's (`lib/player/keys.ts`) and Before/After's. Of the timeline's, only going to
the next or previous edit and marker. Every other timeline key, and the cameras' numbers, do nothing until you leave.

**Where the browser has no full screen for a page part** (an iPhone, an embedded frame without permission, a refused
request): the section fills the window instead with `fixed inset-0 z-50`. Escape and the button close it.

```ts
// lib/player/fullScreen.svelte.ts : owned by Player.svelte
export class FullScreen {
  /** The player fills the screen, or the window where the browser refuses. */
  on = $state(false);
  /** The controls are faded out. */
  idle = $state(false);
  attach(section: HTMLElement): () => void;   // follows `fullscreenchange`, the idle timer, and focus leaving
  toggle(): Promise<void>;
  leave(): Promise<void>;
}
```

`on` is true in the browser's mode when `document.fullscreenElement === section`, and in the fallback by our own flag.
Never set it from the button: the browser can leave by itself. Other panels read `session.fullScreen`, a plain
`$state(false)` on `EditorSession` that the player keeps in step, as it does `session.sideBySide`; a panel that sets it
to false asks the player to leave. The API needs a user's press
([Element.requestFullscreen](https://developer.mozilla.org/en-US/docs/Web/API/Element/requestFullscreen)); call it
directly in the handler, with no `await` before it. Support differs by browser and is partial on iOS
([caniuse](https://caniuse.com/fullscreen)), so ask `document.fullscreenEnabled` and `section.requestFullscreen`, never
the browser's name.

### B. Other takes

On a review card with `item.removed`, a button **Other takes** (`aria-expanded`) beside the comparison buttons. Opened, it
shows one of:

- `Looking for other takes` while it reads;
- a list, one line a take: where it plays in the video now (a chip that goes there) or the chip **Cut**; its words, at
  most three lines; and **Watch**;
- "You said this once." when there are no others;
- "This recording has no transcript yet." when the file has none;
- the engine's error with **Try again**.

**Watch** opens the recording in the source monitor at the start of the take, with the take marked from in to out; Space
plays it. With the marks set, Insert, Overwrite and Append place that take, so using another take needs no new command.

Nothing is read until the button is pressed: a review can list 500 rows.

**Data flow:**

```text
open -> review.before(item)                        the version before the cut (as Before/After finds it)
     -> cutSource(before, media, item.removed)      which file, which seconds
     -> engine.retakes(project, mediaId, start, end)
     -> otherTakes(groups, source, session.timeline)   where each plays NOW
```

The file and seconds must come from the version **before**; where a take plays must come from the **saved** cut. Scarlet
passes one timeline for both, as it shows only waiting calls. Ours shows applied cuts as well.

No `/api` route, setting or database change; `openapi.json` must not change.

## Tasks, in order

A and B touch different files and can be two commits or two agents. Standards that apply: Svelte 5 runes and TypeScript,
existing parts first, the copy rule, docs with behaviour. Checked by `npm run check`, `npm test`, lint hooks, knip and
`engine/check_copies.sh`. New tests fall under tiers `unit` and `e2e` as they are; `scripts/guards/tiers.toml` does not
change. See each test fail first.

### A1. The full-screen state

- **Add** `lib/player/fullScreen.svelte.ts`; **change** `lib/editor/session.svelte.ts` with `fullScreen`.
- **Test (unit)** `lib/player/fullScreen.test.ts` (jsdom has no full screen: put a fake `requestFullscreen`,
  `exitFullscreen` and `fullscreenElement` on it): on follows `fullscreenchange`, not the call; a rejected request falls
  back to the window; no API falls back; 2 s idle while playing hides, not while paused; focus in a `textarea` outside
  leaves, focus inside does not; `attach`'s cleanup removes every listener and timer.

### A2. The player

- **Change** `components/ui/iconRegistry.ts`: `maximize`, `minimize`.
- **Change** `Player.svelte`: `bind:this` on the section; the button; classes in full screen (`bg-black`; the stage
  `flex-1` at every width in place of `aspect-video`; the row faded by `idle`; meters and children hidden with
  `hidden={...}`, not unmounted, or the sound meter's connection to the video is made again).
- **Add** the key as `FULL_SCREEN_SHORTCUT = { id: 'fullScreen', keys: ['ctrl+shift+f'], label: 'Full screen player', group: 'View' }`
  next to the state and in `ALL` of `lib/timeline/shortcutGroups.ts`, as `DICTATE_SHORTCUT` is. Not as a
  `PlayerCommand`: those are also given to the source file's transport.
- The fallback's Escape listens in the capture phase and stops the event: otherwise the same press also closes
  Before/After (`CompareMonitor.svelte:89`) or clears the selection.
- `lib/timeline/userGuide.test.ts` goes red until the guide's key table has the row (last in the View group, before
  Alt+V): same commit.

### A3. Hold edits off

- **Add** to `lib/timeline/keyboard.ts` `worksUnseen(command)`: true for `nextEdit`, `previousEdit`, `nextMarker` and
  `previousMarker` only.
- **Change** `Timeline.svelte` `onkeydown`: return when `session.fullScreen` is true, or `document.fullscreenElement` is set (the
  source monitor's own button), unless `worksUnseen(command)`. **Change** `MulticamPanel.svelte:42` the same way.
- **Change** `ChatPanel.svelte:238`: `ondictate` also sets
  `session.fullScreen = false`.
- **Test (unit)** extend `lib/timeline/keyboard.test.ts`: go through every command and list which work, so a new one is
  held off until someone decides. A `Timeline` or `MulticamPanel` test: Delete, B, Ctrl+Z and `2` run nothing while on.

### A4. End to end

- **Add** `frontend/e2e/full-screen.spec.ts` (tier `e2e`): press the button; `document.fullscreenElement` is the player;
  Space plays (the clock advances); Delete with a clip selected leaves the timeline's version as it was; the button
  leaves. Second test: remove `requestFullscreen` with `page.addInitScript`; the player covers the viewport; Escape
  closes it, and an open comparison is still open. Headless Chromium may refuse full screen: if so, run the first test
  headed in the script's image rather than dropping it, and say so in the report.

### B1. The lookup

- **Add** `lib/scarlet/retakeLookup.ts`: header line as the other files there
  (`// Copied from Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors), apps/web/src/components/review/retakeLookup.ts at v0.1.1683.`),
  with one change: the import becomes `#lib/transcript/transcriptMap.js`.
- **Add** `engine/copies_changed.txt` with the line `frontend/src/lib/scarlet/retakeLookup.ts`. The file does not exist
  yet; `engine/check_copies.sh` reads it as one repo-relative path a line, matched whole, so no comments on that line.
- **Test (unit)** `lib/review/otherTakes.test.ts`, with a small before and after: the source seconds of a cut in the
  middle of a clip that starts at 10 s of its file; a take that still plays gives its place in the **after** cut; a take
  that was cut has none; a cut of one breath inside a take gives no list.

### B2. The version before

- **Change** `lib/review/review.svelte.ts`: take the part of `play` that finds and reads the versions into one private
  method and add `before(item): Promise<Timeline>`. `play` uses the same method; do not write it twice.
- **Test (unit)** extend `lib/review/review.test.ts`: an applied cut uses `item.beforeVersion`; a waiting call
  uses the change's `fromVersion`.

### B3. The list

- **Add** `lib/components/review/OtherTakes.svelte`; **change** `ReviewCard.svelte` to show the button when
  `item.removed`.
- An answer that arrives after the card closed or changed is dropped (count the asks, as `ReviewState.#asked` does).
  Reading again after an edit: where a take plays is derived from `session.timeline`, so it follows by itself; the
  groups are not read again.
- **Watch:** `review.close()`; if that file is already in the source monitor, `session.source.mark(...)` and
  `session.source.seek(start)`; else `session.source.cue(mediaId, start, end)` and set `session.sourceMediaId`; then
  `session.sourceFocused = true`. This is what `matchFrame` does (`lib/timeline/playheadCommands.ts:58`).
- **Go to:** `session.seekVideo(at)`.
- **Test (unit)** `lib/components/review/OtherTakes.test.ts`: nothing is asked before it is opened; the four states; a
  take's words with markup in them show as text; Watch on the file already open seeks it.

### B4. End to end

- **Extend** the spec that covers Review with a cut (or **add** `frontend/e2e/other-takes.spec.ts`, tier `e2e`). The test
  stack has no transcriber, so stub `**/retakes?*` with two takes and use a cut made by the assistant's kind of change;
  check both lines, **Watch** opens the source monitor with the marks, and the chip moves the playhead. The real
  grouping is checked by hand, or with `E2E_TRANSCRIPT=1` on `talk.mp4` placed twice.

### Documentation

- `docs-site/docs/user-guide/timeline-and-transcript.md`: full screen under **Monitors and timecode**, and the key's row.
- `docs-site/docs/user-guide/editing-with-the-assistant.md`: **Other takes** under **Review every change**, including that
  Watch sets the marks on that file.
- `CHANGELOG.md` and `docs/design/08_handoff.md` are the coordinator's.

## Security and privacy

- Nothing leaves the machine: full screen is the browser's, and the takes come from transcripts already on the server.
- A take's words are what was said on a recording: untrusted, shown as text only, never in `{@html}`.
- The browser tells the user how to leave full screen. Do not hide or imitate that message, and do not show a sign-in
  form in full screen: a session that ends goes to the login page, which leaves it.
- **Bounds:** one read a card, only when opened; the engine reads at most 90 s either side of the cut. A 30 s limit on the
  page's side through `AbortSignal.timeout`-style racing, as the client takes no signal here.

## Done when

- [ ] Button and key open and close full screen in Chrome, Firefox and Safari; Escape leaves it.
- [ ] The controls and the pointer are gone 2 s into playing and back on movement.
- [ ] In full screen Delete, blade, undo, insert and the camera numbers change nothing.
- [ ] Before/After can be watched in full screen and is still open after leaving.
- [ ] Without the browser's full screen, the player fills the window.
- [ ] A cut of a repeated line lists the other takes with the right words and places; a line said once says so.
- [ ] Watch shows the right words being said.
- [ ] `npm run check`, `npm test`, knip, `engine/check_copies.sh` and both e2e specs pass.

**Needs a person:** Safari and an iPad; the desktop app's web view on each system; a real recording with real retakes, to
judge whether the groups are useful.

## Traps

- **Looks done, is not:** full screen on the `video` element alone. It fills the screen, but captions drawn by the
  still, the overlays and our controls are gone, and the source monitor and Before/After cannot be seen.
- **Edits behind the picture** are the worst bug here: nothing on screen shows them. A list of what is blocked rots; the
  list must be of what is allowed.
- **Side by side:** the source monitor hangs to the left of the stage (`right-full`). `overflow-hidden` on the section
  would cut it off.
- **The page behind** keeps its scroll position and focus; do not move either on leaving.
- **`removed` is on the clock before the cut.** Looking it up in the present cut gives a wrong but believable line.
- **`cue` alone does nothing** when the same file is already open: the cued time waits for the next file.
- **Watch replaces the marks** the user had on that file. Say so in the guide; do not hide it.
- A cut across two recordings: `cutSource` takes the larger part. That is right for a line; do not try to list both.
- Do not add "Use this take" that edits the cut by itself: see J2.

## Judgement calls for the owner

- **J1. Should the key also start playing,** as Final Cut's does? **Recommended:** no. Space is right there, and a key
  that opens and closes is easier to learn.
- **J2. A button that swaps the cut take for another?** It must fit another length and move what follows, which is an edit
  worth reviewing. **Recommended:** not now. **Watch** plus Insert does it by hand, and **Revise** ("use the second
  take") has the assistant do it.
- **J3. Show other takes on every cut card, or only where there are some?** Knowing needs a read for each card.
  **Recommended:** the button on every cut, read when pressed.
- **J4. Keep marks in and out (I, O) working in full screen?** **Recommended:** no, since the marks cannot be seen on the
  cut there; easy to allow later in `worksUnseen`.
