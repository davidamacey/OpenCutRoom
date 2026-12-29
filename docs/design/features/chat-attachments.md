# Attach pictures and PDFs to a message to the assistant

Size: M\
Depends on: nothing

## Summary

You will be able to attach files to a message: a picture of the look you want, a logo, a brief as a PDF, a screenshot of
what is wrong. Press the paperclip beside **Send**, paste a picture, or drop files on the message box.

Each file shows as a small chip with its name and picture, and can be taken off again before you send. The sent message
shows its files, and the assistant can open them, including the pages of a PDF.

Today the message box takes text only. The editing engine already accepts, stores and reads attached files; our page has
no way to give it any.

## What exists today

Checked at our `main` after 0.5.0, engine pin `v0.1.1683`. Paths starting `S/` are in `engine/.scarlet/` (made by
`engine/prepare.sh`); the others are ours, and `lib/` is `frontend/src/lib/`.

**The engine has every route.** Nothing is needed in Rust.

| Part | Where | What it does |
| --- | --- | --- |
| Upload | `S/apps/server/src/routes/graphics.ts:69` | `POST /projects/:id/attachments`, multipart field `file`, one file a call, answers 201 `{attachment: {id, name, size, mime?}}` |
| Upload limits | `S/apps/server/src/services/graphics.ts:87` | 200 MB a file; 413 `attachment_too_large`, 400 `bad_upload`, 400 `missing_file` |
| Read back | `S/apps/server/src/routes/graphics.ts:128` | `GET /projects/:id/attachments/:attachmentId` |
| Client | `S/packages/shared/src/client.ts:875` | `uploadAttachment(projectId, file, name)`; it takes no abort signal |
| New request | `S/packages/shared/src/tasks.ts:310` | `context.attachments`, at most 20 |
| Answer | `S/packages/shared/src/tasks.ts:527`, `S/apps/server/src/routes/tasks.ts:305` | `AnswerOptions.attachments`; text may then be empty |
| Check | `S/apps/server/src/services/graphics.ts:143` | each id must be a file attached in this project, else `unknown_attachment` |
| What the model is told | `S/packages/mcp/src/prompt.ts:1385` | one line a file: name, kind, size, id, path |
| How it opens one | `attachment_read` in `S/packages/mcp/src/graphics-tools.ts` | pictures (HEIC, AVIF, TIFF and BMP converted; over 4 MB scaled down), PDF pages (up to 8 a call), Word and text files as text |

`cutroom-mcp/src/server.ts` builds Scarlet's own MCP server and adds our tools, so the assistant already has
`attachment_read`.

**Nothing of ours blocks it.** `crates/cutroom-server/src/proxy.rs:94` (`checked_body`) reads a write's body only when it
is JSON; multipart is streamed on untouched. `import_guard.rs:27` looks for the keys `path`, `paths`, `folder`, `folders`
and `sources`, and an attachment sent in a request has none of them. The engine's other form of the upload, JSON
`{path}`, is held to the media folders by that guard; this plan does not use it.

**Limits of the engine to design around:**

- There is no route that deletes an attachment. One taken off before sending stays in the project's folder.
- A new request needs words: `CreateTaskRequest.instruction` is `min(1)` (`S/packages/shared/src/tasks.ts:747`).
  Only an answer may be files alone.
- More than 20 files over a request and its answers is refused with `too_many_attachments` (`routes/tasks.ts`, answer).
- A model that cannot see pictures is given a picture's name, size and path only.

**Ours, all text only:**

- `lib/components/chat/Composer.svelte`: `onsend(text)` (:29); `post()` clears the draft only after success (:82-100);
  Send is off without text (:194).
- `lib/components/chat/ChatPanel.svelte:96` `send`: an answer goes to `store.answer`, anything else to `store.send`.
- `lib/chat/request.ts:21` `taskRequest`, `lib/chat/chatStore.svelte.ts:95` `send` and `:111` `answer`.
- `lib/chat/messages.ts:13,50`: a `request` or `answer` line carries `text` and nothing else.
- `lib/components/chat/MessageList.svelte:46` draws both.

**Scarlet's page** does it in React with zustand stores (`S/apps/web/src/stores/attachments.ts`,
`components/agent/ComposerAttach.tsx`, `ComposerAttachments.tsx`, `lib/attachmentKinds.ts`). All of these import React,
its stores or its client, so none can be copied byte for byte. Port the behaviour.

## Design

### What the user sees

1. **Paperclip button** in the composer's button row, before the microphone. Label **Attach files**. It opens the
   browser's file picker, several at once.
2. **Paste** in the message box: files on the clipboard are attached. If the clipboard also has text, the text is pasted
   as usual.
3. **Drop** on the message box. While files are dragged over it, the box shows a dashed outline and "Drop to attach".
4. **Chips** between the box and the button row, one a file, wrapping: a 40 px thumbnail for a picture, else a file icon;
   the name (cut short, whole in `title`); then one of `Adding`, the size, or the error in red; and a remove button
   named `Remove <file name>`.
5. **A line under the chips**: "These files go to <model name>, a cloud model, with your message." With a model of your
   own: "These files stay on your own model server." With no model picked yet, no line.
6. **A warning** in place of that line when a picture is attached and the picked model takes text only: "<model name>
   can't see pictures. It is told the file's name only."
7. **Send:**
   - waits for uploads still running (button reads `Sending`), then sends;
   - a file that failed stops the send: "One file could not be added. Remove it or add it again.", draft kept;
   - a new request with files and no words keeps Send off, with `title` "Say what to do with the files";
   - an answer with files and no words can be sent.
8. **After sending**, the draft and the chips clear. If the send failed, both stay, and the files are not uploaded again.
9. **In the thread**, a sent message lists its files under the words: a picture as a thumbnail (at most 160 px high) that
   opens in a new tab, any other file as a chip with name and size that downloads.

Files accepted: pictures (`png jpg jpeg webp gif heic heif avif bmp tif tiff`), `pdf`, and documents the engine reads as
text (`docx txt md csv srt vtt`). See J1. Anything else is refused at once by a toast: "Add footage and sound under
Media. A message takes pictures, PDFs and text files." SVG and HTML are not accepted: see Security.

### Data flow

```text
pick / paste / drop -> AttachmentDraft.add(files)
  -> engine.uploadAttachment(projectId, file, file.name)      (multipart through /engine/*)
  -> chip becomes ready with the engine's {id, name, size, mime}
Send -> draft.settled() -> store.send(..., {attachments}) or store.answer(task, text, {attachments})
  -> task.context.attachments -> MessageList draws them from GET .../attachments/:id
```

One `AttachmentDraft` belongs to the chat panel, not to a conversation: the message text works the same way today (it
stays in the box when another chat is opened). It is kept in memory only, like the text.

No `/api` route, no setting and no database change. `openapi.json` must not change.

### New and changed parts

- `lib/chat/attachments.svelte.ts` (new): the draft's files and the rules for what may be attached.
- `lib/components/chat/AttachmentChips.svelte` (new): the chips, for the draft and for a sent message.
- Reused: `Icon` (add `paperclip`, `file-text` and `image` to `components/ui/iconRegistry.ts`), the `chip` and `btn-sm`
  classes, `toast`, `announce`, `engineError`, `isLocalAgent` and the picked choice from `lib/chat/agentChoices.ts`.
  `ui/FilePicker.svelte` is a labelled form field and does not fit in the row: use a hidden `input type="file"` opened by
  the button, as `components/inspector/LookGroup.svelte:192` does.
- Whether a model sees pictures: `agentCapabilities(choice.agent, undefined, choice.model, inputs).images` from
  `@scarlet/shared` (`S/packages/shared/src/capabilities.ts:534`), where `inputs` is `inputModalities` of the choice's
  first profile. Hosts report it; never keep a list of models.

```ts
// lib/chat/attachments.svelte.ts
export const MAX_FILES = 20;                       // the engine's limit for one request
export const MAX_BYTES = 200 * 1024 * 1024;        // the engine's limit for one file
export interface DraftFile {
  key: string;
  name: string;
  size: number;
  state: 'adding' | 'ready' | 'failed';
  preview?: string;                                // object URL, pictures the browser can draw
  attachment?: TaskAttachment;
  error?: string;
}
export class AttachmentDraft {
  files = $state.raw<readonly DraftFile[]>([]);
  constructor(projectId: string, upload = engine.uploadAttachment.bind(engine)) {}
  /** Starts the uploads. Answers why files were left out, as one sentence, or null. */
  add(files: readonly File[]): string | null;
  remove(key: string): void;
  /** Waits for the uploads under way. Rejects when one failed. */
  settled(): Promise<TaskAttachment[]>;
  /** Drops the files of a message that was taken, and no others. */
  sent(attachments: readonly TaskAttachment[]): void;
  dispose(): void;
}
```

Documentation used: [DataTransfer.files](https://developer.mozilla.org/en-US/docs/Web/API/DataTransfer/files),
[paste event](https://developer.mozilla.org/en-US/docs/Web/API/Element/paste_event),
[URL.revokeObjectURL](https://developer.mozilla.org/en-US/docs/Web/API/URL/revokeObjectURL_static),
[input accept](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Attributes/accept).

## Tasks, in order

Standards that apply: Svelte 5 runes and TypeScript, existing parts first, docs with behaviour. Checked by
`cd frontend && npm run check && npm test`, the lint hooks and knip. All new tests fall under tiers that exist
(`unit`: `frontend/src/**/*.test.ts`; `e2e`: `frontend/e2e/**`), so `scripts/guards/tiers.toml` does not change. Write
each test first and see it fail.

### 1. The draft's files

- **Add** `lib/chat/attachments.svelte.ts` as above, and `acceptedFile(name, type)`.
- Uploads run at most three at a time, so 20 files don't open 20 connections beside the player's.
- An upload that finishes after its file was removed changes nothing.
- `add` leaves out files over 20, over 200 MB, empty, or of another type, and says which in one sentence.
- Previews only for types every browser draws (`png jpeg webp gif avif bmp`); revoke each URL on `remove`, `sent` and
  `dispose`.
- A pasted picture is often called `image.png`: rename to `Pasted picture <n>.png` so two can be told apart.
- **Test (unit)** `lib/chat/attachments.test.ts`, with a fake upload whose promises the test resolves: the 21st file is
  refused; 200 MB passes and one byte more does not; `settled` waits; it rejects when one failed; a removed file is not
  in `settled`; `sent` keeps a file added while the message was on its way; every object URL made is revoked.

### 2. Carry them in the request and the answer

- **Change** `lib/chat/request.ts`: `RequestOptions.attachments?: readonly TaskAttachment[]`, put in `context` only when
  there are some.
- **Change** `lib/chat/chatStore.svelte.ts`: `answer(task, text, attachments = [])` adds them to `AnswerOptions`.
- **Test (unit)** extend `request.test.ts` (present with files, no `attachments` key without) and
  `chatStore.skills.test.ts` or a new `chatStore.answer.test.ts` (the fifth argument of `answerTask` has both
  `expectedQuestion` and `attachments`).

### 3. The composer

- **Add** `AttachmentChips.svelte`: props `files`, `onremove?`. Without `onremove` it is the read-only form.
- **Change** `Composer.svelte`: takes `files: AttachmentDraft`, `filesOnly: boolean` (true for an answer) and a `notice`
  snippet or string; `onsend: (text, attachments) => Promise<void>`. In `post()`:
  1. set `sending`, then `const attachments = await files.settled()`;
  2. call `onsend(text, attachments)`;
  3. on success clear the text as today and call `files.sent(attachments)`.
  Keep the order "text typed meanwhile is the next message" (:90) true for files too.
- The Send-while-speaking path (:69-80) goes through the same `post()`; do not add a second one.
- `onpaste`: `preventDefault` only when the clipboard has files and no `text/plain`.
- Drag: accept only when `dataTransfer.types` includes `Files`. Clips dragged from the Media panel carry `text/plain`
  (`components/media/MediaRow.svelte:46`) and must pass through untouched.
- **Change** `ChatPanel.svelte`: make the `AttachmentDraft`, dispose it, pass the notice, pass files on in `send`.
- **Test (unit)** extend `Composer.test.ts`: a pasted picture makes a chip and leaves the text alone; Send while a file is
  adding calls `onsend` once, after it is ready; a failed `onsend` keeps text and chips; files without words send only
  with `filesOnly`. Extend `ChatPanel.test.ts`: the notice names the model; a text-only model shows the warning.

### 4. Sent messages show their files

- **Change** `lib/chat/messages.ts`: `request` and `answer` entries get `files?: TaskAttachment[]`. A request's come from
  `task.context.attachments`. An answer's come from `event.data.attachmentIds` matched against
  `task.context.attachments`: the engine adds an answer's files to the request's own list, so take those named by an
  answer off the request's line, or they show twice. Read `event.data` as unknown and check that it is a list of strings.
- **Change** `MessageList.svelte`: `AttachmentChips` under the words. Address: `engine.fileUrl('/projects/<id>/attachments/<id>')`
  with both parts through `encodeURIComponent`. Thumbnails `loading="lazy"`; on `onerror` fall back to the file chip
  (a HEIC picture does not draw in most browsers). Links for other files use the `download` attribute.
- **Test (unit)** extend `messages.test.ts`: request files; an answer's files are on the answer and not on the request;
  odd `event.data` gives no files and does not throw.

### 5. End to end

- **Add** `frontend/e2e/attachments.spec.ts` (tier `e2e`). `stubAssistant` in `frontend/e2e/dictation.spec.ts` stubs the
  hosts and answers new requests: move it to `frontend/e2e/support/assistant.ts` and give it the whole request body
  rather than only the instruction, so both specs use one helper. **Uploads are not stubbed**: they go through
  cutroom to the real engine.
- Steps: attach `fixtures/card.png` with `setInputFiles`; chip shows; write words; Send; the request body has
  `context.attachments[0].id`; `GET` of that id through `/engine/api` answers the same number of bytes as the fixture.
  Then: attach a file and remove it, send, and the request has no attachments. Then: `bars.mp4` is refused with the toast
  and no upload is made.
- **Extend** `frontend/e2e/live-assistant.spec.ts` (runs only with `E2E_ASSISTANT=1`): attach `card.png`, ask which
  words are on the card, expect them in the reply. This is the only check that a model really opens the file.

### 6. Documentation

- `docs-site/docs/user-guide/editing-with-the-assistant.md`: a section **Attach files** after **Chat** (the ways to
  attach, types, 20 files and 200 MB, that a text-only model sees names only, that a file taken off before sending stays
  in the project's folder), and a sentence under **What leaves your computer**.
- `CHANGELOG.md` and `docs/design/08_handoff.md` are the coordinator's.

## Security and privacy

- **What leaves the machine:** the attached files, to the provider of the model picked for that request. The line under
  the chips says so before sending. An upload alone goes only to the user's own server.
- **Keys:** none are involved. cutroom adds the engine's token; the page never sees it.
- **Untrusted input:** names and content come from files. Render names as text only, never in `{@html}`. The engine
  cleans the stored name. What a PDF says is model input the user chose to give; it changes nothing by itself, and every
  timeline change still goes to Review.
- **Showing a file:** do not put an attached file in an `iframe`, `object` or `embed`, and do not build markup from it.
  Pictures go in `img`. Everything cutroom proxies that is not the page itself is answered with a policy that runs
  nothing (`crates/cutroom-server/src/security.rs:26`); keep relying on that and add no exception.
- **Bounds:** 20 files, 200 MB each, three uploads at once. There is no overall timeout, because a large file on a slow
  link is legitimate; Remove hides a stuck one and it no longer holds Send.

## Done when

- [ ] A picture can be attached by button, by paste and by drop, and taken off again.
- [ ] A PDF can be attached; the request carries its id; the file on the server has the same size.
- [ ] Send with an upload still running sends once, with the file.
- [ ] A failed send or upload loses neither words nor files.
- [ ] A question can be answered with a file and no words.
- [ ] The sent message shows its files after a page reload.
- [ ] Dragging a clip from Media to the timeline still works.
- [ ] `npm run check`, `npm test`, knip and the e2e spec pass; `openapi.json` is unchanged.

**Needs a real model:** that the assistant opens a picture and a PDF page (`E2E_ASSISTANT=1`), once on a cloud model and
once on a local model with no picture support.
**Needs a person:** pasting a screenshot on macOS and Windows, and a HEIC photo from a phone.

## Traps

- **Looks done, is not:** the chip shows and the message sends, but the id is not in `context.attachments`. The model then
  answers politely about a file it never got. The e2e test must read the request body.
- **Twice in the thread:** the engine merges an answer's files into the request's list (task 4).
- **`too_many_attachments`** counts earlier files of the same request, so an answer with 5 files can be refused though
  the page counts 5. Show the engine's own message and keep the chips.
- **`instruction` cannot be empty.** Do not invent words for the user to get past it.
- **Upload before send:** uploading only at Send makes every send slow and loses the error until too late.
- **Object URLs** not revoked hold the whole file in memory; ten phone photos are 50 MB.
- **`mime` may be missing** from the engine's answer; decide the kind from name and type together.
- A PDF may not open in the browser's own viewer from the engine's address, because of the policy above. That is why it
  downloads. Do not loosen the policy.
- `Composer.svelte` uses Enter to send. Focus must return to the box after picking a file, or Enter presses the
  paperclip again.

## Judgement calls for the owner

- **J1. Which types?** The request is for pictures and PDFs. The engine also reads Word and text files with no more work
  of ours. **Recommended:** take them too, since a script or brief is often one. Sound and video stay out: they belong in
  Media, where they are transcribed.
- **J2. Files taken off before sending stay on disk** with the project, because the engine has no delete. **Recommended:**
  accept and say so in the guide; removing the project removes them. Adding a delete means a patch to the engine.
- **J3. Attaching a file that is already in Media** (Scarlet lets you drag one into the message as
  `context.mediaIds`). **Recommended:** leave out here. It is a different thing (naming footage, not sending a file) and
  a small follow-up.
- **J4. Ask before the first file goes to a cloud model?** **Recommended:** no dialog. The line under the chips names the
  model each time, as elsewhere in the app.
