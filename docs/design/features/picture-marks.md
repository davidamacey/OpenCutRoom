# Draw on the picture to show the assistant what you mean

Size: M\
Depends on: chat-attachments

## Summary

You will be able to pause the video, draw on the picture, and send that with your message: circle a face, box a sign, or
put a dot where the title should go, then write "blur this" or "put the logo here".

A small set of tools under the player has a pen, a box, a point, undo and clear. The marked frame shows as a chip by the
message box. When you send, the assistant gets the picture with your marks on it and their exact place and time.

Today you can only describe a place in words. The editing engine already understands marks; our page cannot make them.

## What exists today

Checked at our `main` after 0.5.0, engine pin `v0.1.1683`. Paths starting `S/` are in `engine/.scarlet/`; `lib/` is
`frontend/src/lib/`.

**The engine takes marks. No route is missing.**

| Part | Where |
| --- | --- |
| `PictureMark` (`draw`, `box` or `point`; `box` x, y, w, h from 0 to 1; at most 200 `points`) and `PictureMarks` (1 to 20 marks, `attachmentId`, `time`, `version?`, `mediaId?`) | `S/packages/shared/src/tasks.ts:23-45` |
| `context.pictureMarks` of a new request; `AnswerOptions.pictureMarks` | `tasks.ts:314`, `:527` |
| The marked picture must be one of the message's own attachments, else `unknown_attachment` | `S/apps/server/src/routes/tasks.ts:111`, and the same in the answer route |
| What the model is told: time, version, and each mark as "a box over 0.10–0.40 across and ..." with the attachment's id | `S/packages/mcp/src/prompt.ts:1387-1394`, `:1442` |
| The cut's frame as a picture | `GET /projects/:id/versions/:version/frame?view=monitor&frame=&format=` (`S/apps/server/src/routes/renders.ts:220`): 960 px on the long side; with `w=full` a PNG at full size drawn from the originals |
| A source file's frame | `GET /media/:id/frame?t=&w=` (`engine.frameUrl`, `S/packages/shared/src/client.ts:434`) |

An answer's marks are kept with the request only when the request had none of its own; the picture with the marks drawn on
it still reaches the model as a file. That is the engine's rule, and fine.

**Nothing of ours blocks it.** The request is JSON without any key the import guard checks
(`crates/cutroom-server/src/import_guard.rs:27`), and frames come through the proxy as `GET`.

**Ours, to reuse:**

- `lib/components/player/Player.svelte`: the stage (`relative`, :104), the video with `object-contain` whose click
  toggles play (:117), the overlays (:152-162), the transport row (:165-232), `covered` (:60).
- `lib/player/still.ts:10` `cutStillUrl`: the address of the cut's still at a time.
- `lib/masks/geometry.ts` `canvasPoint`: a place in the window on the letterboxed canvas.
- `lib/components/masks/MaskOverlay.svelte`: the same kind of job for AI masks: a button over the whole monitor that
  takes pointer and keys, pauses, and has a keyboard way to mark. Follow its structure.
- `lib/components/player/SafeZones.svelte:62`: an SVG that lies exactly on the picture. Its default
  `preserveAspectRatio` does the same letterboxing as `object-contain`.
- `lib/editor/session.svelte.ts:168` `place`, `:36` `opened`, `:175` `seekVideo`.
- From **chat-attachments**: `lib/chat/attachments.svelte.ts` (`AttachmentDraft`), `AttachmentChips.svelte`, and
  `attachments` in `taskRequest`, `ChatStore.send` and `ChatStore.answer`.

**Scarlet's own page** has it (`S/apps/web/src/components/player/PictureMarks.tsx`, `stores/pictureMarks.ts`,
`components/agent/ComposerAttachments.tsx:246` `sendMarks`): React and zustand, so ported, not copied. Two files are
framework-free, import only a type, and **can be copied byte for byte**:

- `S/apps/web/src/components/player/pictureMarkGeometry.ts` (rounding, thinning a line to 200 points, bounds, moving)
- `S/apps/web/src/lib/markedFrame.ts` (`markedFramePicture(url, marks)`: the frame with the marks on it as a PNG)

## Design

### What the user sees

**Tools.** In the transport row, after the timecode, a toolbar named **Mark the picture** with three toggle buttons:
**Draw**, **Box**, **Point**. Pressing one pauses the video and starts marking the frame under the playhead; pressing the
lit one again ends it. While a frame is marked, **Undo mark** and **Clear marks** appear beside them, with
"0:07 · 2 marks".

**On the picture** while marking: a crosshair pointer. Drag to draw a line or a box; a press that hardly moves puts a
point, whichever tool is on. Lines are drawn in a light ink with a dark edge, so they show on any picture. A small bar at
the foot says what to do and has **Done**.

**Keys** while marking, only when no text field has focus:

| Key | Does |
| --- | --- |
| Alt+M, any time | start marking with the last tool; again: end |
| D, B, P | pick the tool |
| Arrows (Shift: ten times as far) | move a cross |
| Enter | Point: a point at the cross. Box: first corner, then the opposite one |
| Ctrl+Z | take back the last mark; with none left it does nothing (it never undoes an edit) |
| Escape | end marking |

Drawing by hand has no keyboard way; the box and the point do, so nothing can be said by pointer only.

**Marking ends** when the video plays, when the playhead moves to another frame, when another monitor covers the picture,
and on **Done**. The marks stay with the message.

**Chip.** By the message box a chip shows "Marked frame 0:07" with a small picture of the frame and its marks, and a
remove button. Pressing it goes back to that frame; there the marks show again whenever the player rests on it, and can
be added to. If the cut has changed since, the chip says "from an earlier version" and going back does not draw the
marks on the changed picture.

**One frame a message** (the engine takes one). Marking another frame while marks are waiting asks nothing: the tools
take you back to the marked frame, as Scarlet does, with the toast "This message already has a marked frame. Clear its
marks to use another." See J2.

**Where it works:** on the whole cut, and on a video or picture open in the source monitor. Not on Before/After, not
inside an opened compound clip, and not on a sound file: the tools are off, with a `title` that says why.

### Data flow

```text
tool pressed -> wait for saves under way -> pause -> frame = {time, version | mediaId, url, marks: []}
draw -> marks in fractions of the frame
Send -> markedFramePicture(url, marks) -> PNG -> engine.uploadAttachment -> {id}
     -> request: attachments [..., that file], pictureMarks {attachmentId, time, version | mediaId, marks}
     -> on success: clear the frame
```

- **Time and version** must be of the same saved cut. Press during a pending save: `timeline.busy` is true, so wait with
  `await timeline.inTurn(async () => {})` as `lib/timeline/controller.svelte.ts:720` does, then read
  `session.timeline.version` and the playhead. The time sent is the start of the frame, `frame / fps`, with the frame
  worked out as `cutStillUrl` does.
- **The picture sent** is the engine's still of that frame at monitor size, not a grab of the `video` element. The still
  is exact, is there when the stream has nothing decoded, and holds captions and effects.
- For a source file: `mediaId` and the file's own time (`session.source`), picture from
  `engine.frameUrl(mediaId, time, 960)`. `GET /media/:id/frame` clamps a time past the end.

### New parts

```ts
// lib/marks/markedFrame.svelte.ts : one per editor session, found with `pictureMarking(session)`,
// a WeakMap as `maskWork(session)` in lib/masks/work.svelte.ts
export type Tool = PictureMarkKind;                          // 'draw' | 'box' | 'point'
export interface MarkedFrame {
  time: number;
  version?: string;                                          // the cut, or
  mediaId?: string;                                          // a source file
  url: string;
  width: number; height: number;                             // the picture's shape, for the overlay's viewBox
  marks: readonly PictureMark[];
}
export class PictureMarking {
  frame = $state.raw<MarkedFrame | null>(null);
  marking = $state(false);
  tool = $state<Tool>('draw');
  start(at: Omit<MarkedFrame, 'marks'>): 'started' | 'other-frame';
  add(mark: PictureMark): boolean;                           // false at 20
  undo(): void;
  stop(): void;                                              // a frame with no marks goes
  clear(): void;
  /** Uploads the marked picture once; a second Send after a failure uses the same file unless the marks changed. */
  send(projectId: string): Promise<{ attachment: TaskAttachment; marks: PictureMarks } | null>;
}
```

- `lib/components/player/PictureMarks.svelte` (new): the drawing surface and the marks shown on their frame.
- `lib/components/player/MarkTools.svelte` (new): the toolbar.
- `lib/components/marks/MarksDrawing.svelte` (new): the SVG of a frame's marks, used on the player and in the chip.
- `lib/scarlet/pictureMarkGeometry.ts`, `lib/scarlet/markedFrame.ts` (copied).

SVG: `viewBox="0 0 {width} {height}"`, points multiplied by the size (a `viewBox` of 0 to 1 squashes on a frame that is
not square), `vector-effect="non-scaling-stroke"`.

Documentation used:
[setPointerCapture](https://developer.mozilla.org/en-US/docs/Web/API/Element/setPointerCapture),
[touch-action](https://developer.mozilla.org/en-US/docs/Web/CSS/Reference/Properties/touch-action),
[HTMLCanvasElement.toBlob](https://developer.mozilla.org/en-US/docs/Web/API/HTMLCanvasElement/toBlob).

No `/api` route, setting or database change; `openapi.json` must not change.

## Tasks, in order

Standards that apply: Svelte 5 runes and TypeScript, existing parts first, the copy rule for Scarlet's files, docs with
behaviour. Checked by `npm run check`, `npm test`, lint hooks, knip and `engine/check_copies.sh`. New tests fall under the
tiers `unit` and `e2e` as they are; `scripts/guards/tiers.toml` does not change. See each test fail first.

### 1. Copy the two files

- **Add** both under `lib/scarlet/`, first line exactly as the others there:
  `// Copied from Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors), <path in Scarlet> at v0.1.1683.`
  and the rest byte for byte. That folder is already left out of Prettier and ESLint. `NOTICE` covers copied files.
- `isClosedDraw` and `translateMark` are not used here (J3). Add the file to `ignoreIssues` with `["exports"]` in
  `frontend/knip.json`, as `transcriptMap.ts` has.
- **Check:** `engine/check_copies.sh` passes; change a letter in the copy and it fails.

### 2. The state

- **Add** `lib/marks/markedFrame.svelte.ts`.
- **Test (unit)** `lib/marks/markedFrame.test.ts`: the 21st mark is refused; undo takes back the last; `stop` drops an
  empty frame and keeps one with marks; starting on another frame while marks wait answers `other-frame` and changes
  nothing; `send` uploads once for two calls with the same marks and again after a change; the result carries `version`
  or `mediaId`, never both.

### 3. From pointer to mark

- **Add** `lib/marks/draw.ts`, pure: `markOf(tool, from, points)` after Scarlet's `shape`: a point when both sides are
  under 0.01, a box from its two corners, a line thinned to 200 points. Points closer than 0.004 are skipped. Credit it:
  `// From Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors): ...`, as
  `lib/dictation/voiceLevel.ts` does.
- **Test (unit)** `lib/marks/draw.test.ts`: a box drawn from lower right to upper left; a 1,000-point line has 200 and
  keeps its ends; a drag beyond the edge stays within 0 to 1; a tiny press is a point with each tool.

### 4. Drawing on the player

- **Add** `MarksDrawing.svelte`, `PictureMarks.svelte`, `MarkTools.svelte`; **change** `Player.svelte` to mount them (the
  overlay after `MaskOverlay`, so it lies above it; the tools in the transport row).
- Pointer positions go through `canvasPoint` and are divided by the frame's size. Do not divide by the stage's
  rectangle: the bars beside the picture would shift every mark.
- `touch-none` and pointer capture; only the primary pointer and button 0; `pointercancel` drops the stroke.
- The surface covers the whole stage and takes the click, so the video under it does not start.
- Keys on the surface itself with `stopPropagation`, as `MaskOverlay` does, so D, B, P, Ctrl+Z and Escape do not reach
  the timeline. The surface takes focus when marking starts.
- Starting to mark ends picking for an AI mask, and the other way round: two crosshairs must never be up together.
- On the source monitor, lay the overlay inside `SourceMonitor.svelte` over the media, above the native controls while
  marking only.
- **Alt+M:** `MARK_SHORTCUT = { id: 'markPicture', keys: ['alt+m'], label: 'Mark the picture for the assistant', group: 'Assistant' }`
  beside the feature, in `ALL` of `lib/timeline/shortcutGroups.ts` after `DICTATE_SHORTCUT`, matched as
  `lib/dictation/keys.ts` does. M alone is "Add a marker" and stays that.
- **Test (unit)** `lib/components/player/PictureMarks.test.ts` with a stage of known size (stub
  `getBoundingClientRect`): on a 16:9 cut in a square stage a drag over the picture's middle half gives
  `box ≈ 0.25, 0.25, 0.5, 0.5`; a press on the bar beside the picture does not make a mark outside 0 to 1; Ctrl+Z reaches
  no timeline listener; playing ends marking; the click does not toggle play.
- `lib/timeline/userGuide.test.ts` goes red until the guide's key table has the new row: do both in one commit.

### 5. Send it with the message

- **Change** `RequestOptions` with `pictureMarks`, `taskRequest` (into `context`), `ChatStore.answer`.
- **Change** `ChatPanel.svelte`: before sending, `marking.send()`; its attachment goes with the others and counts as one
  of the 20 (`AttachmentDraft` must know one place is taken). Clear the frame only when the message was taken.
- **Change** `Composer.svelte`: the marked frame is one more chip; a frame with marks counts as a file for "can send
  without words" (answers only).
- In the thread the marked picture shows as any attached picture does. Nothing more to build.
- **Test (unit)** extend `request.test.ts` and `ChatPanel.test.ts`: the request has the file and `pictureMarks` with the
  same id; a failed upload sends nothing and keeps the marks; a failed send keeps the marks and does not upload twice.

### 6. End to end

- **Add** `frontend/e2e/picture-marks.spec.ts` (tier `e2e`), with `support/assistant.ts` `stubAssistant` from
  chat-attachments and real uploads. Place `bars.mp4`; press **Box**; drag with `page.mouse` over a known part of the
  picture; write words; Send. Expect the request's `pictureMarks.marks[0].box` within 0.02 of what was dragged,
  `version` equal to the project's timeline version and `time` at the playhead; the attachment exists on the engine and
  is a PNG. Then: undo, clear, and an edit after marking turns the chip to "from an earlier version".
- **Extend** `live-assistant.spec.ts` (`E2E_ASSISTANT=1`): box one of the colour bars, ask which colour is in the box.

### 7. Documentation

- `docs-site/docs/user-guide/editing-with-the-assistant.md`: a section **Point at the picture** after **Attach files**,
  and a sentence under **What leaves your computer**.
- `docs-site/docs/user-guide/timeline-and-transcript.md`: the row for Alt+M in the key table.
- `CHANGELOG.md` and `docs/design/08_handoff.md` are the coordinator's.

## Security and privacy

- **What leaves the machine:** one picture of the marked frame, to the provider of the model picked, when the message is
  sent. It is made in the browser and first uploaded to the user's own server. Removing the chip before sending uploads
  nothing. The chat-attachments line that names the model covers it.
- The frame is what the monitor shows. If the library holds a blur for a picture in it, that blur is not on the engine's
  frames today (known, `docs/design/08_handoff.md` §1.1). The user sees the picture they mark, so nothing new is sent
  unseen; the guide should say "the frame is sent as you see it".
- No keys are involved and no server code changes.
- **Bounds:** 20 marks, 200 points a line, one frame of at most 960 px. Give the frame's fetch a 30 s limit: the copied
  `markedFramePicture` has none, so race it with a timeout in `send` and report "The frame did not arrive. Try again."
- Marks are numbers only; the file name is made by us (`Marked frame 0.07.png`: a colon is not allowed in Windows names).

## Done when

- [ ] Draw, box and point work with a mouse, a pen and a finger on the cut and on a source file.
- [ ] The box that arrives in the request is where it was drawn, on 16:9, 9:16 and a letterboxed window.
- [ ] The picture that is sent has the marks in the same place as on screen.
- [ ] The chip goes back to the frame; undo and clear work; Ctrl+Z while marking never undoes an edit.
- [ ] A failed send loses nothing.
- [ ] Marking is off, with a reason, on Before/After, inside a compound clip and on sound.
- [ ] Keyboard only: a box and a point can be made and sent.
- [ ] `npm run check`, `npm test`, knip, `engine/check_copies.sh` and the e2e spec pass.

**Needs a real model:** that it acts on the marked place ("blur this", "put the title here") with a model that sees
pictures. **Needs a person:** a touch screen, and whether the ink reads well on bright and dark footage.

## Traps

- **Looks done, is not:** marks look right on screen because screen and stage share the same mistake (dividing by the
  stage rather than the picture). Only a letterboxed test with numbers shows it.
- **Wrong version:** reading the version while an edit is still saving sends a version the frame is not from. The engine
  takes it, and the model looks at another picture.
- **The stage's own click** starts the video (`Player.svelte:117`). If the surface lets the click through, the first
  mark ends marking.
- **Clicks on the source monitor** also move the keys to it (`lib/player/focus.ts`). Marking must not depend on focus.
- **Closing a compound clip** changes what `session.playhead` counts. Tools are off inside one, and an open frame stops
  when `session.opened` changes.
- **The still can be slow** when the engine has to render it. Marking starts at once on what is on screen; only the send
  waits.
- The canvas in `markedFramePicture` needs a same-origin picture. It is one through `/engine`; an absolute address to
  another host would make `toBlob` throw.
- A frame number past the end is refused by the engine (`outside_timeline`): use `cutStillUrl`'s clamp.
- Do not draw the numbers or names of marks on the picture: the model is told each mark in words, in order.

## Judgement calls for the owner

- **J1. Size of the picture sent:** 960 px (the monitor's still, quick) or full size (drawn from the originals, slower,
  several MB). **Recommended:** 960 px. The mark's place is exact either way, and the assistant can look at the frame
  itself at a larger size.
- **J2. A second frame while one is marked:** go back to the first (Scarlet's way), or replace it. **Recommended:** go
  back, so marks are never lost by a slip.
- **J3. Moving a mark after drawing it** (Scarlet can). **Recommended:** leave out of the first version; undo and redraw
  is quick, and grabbing makes the overlay catch clicks when not marking.
- **J4. Key:** Scarlet uses M, which is our "Add a marker" (Final Cut's key). **Recommended:** Alt+M; it can be changed
  in the shortcuts list.
