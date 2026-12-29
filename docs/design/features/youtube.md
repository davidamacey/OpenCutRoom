# Upload a finished video to YouTube, with chapters

Size: M\
Depends on: nothing

## Summary

You will be able to connect your YouTube channel in Settings, then send the finished video from the Export page with a
title, a description, chapter times and a visibility (private unless you change it), and watch the upload's progress.
When you ask the assistant to publish to YouTube, its button will open that place in Export.
Today the engine under OpenCutRoom can already do the whole upload, but the page has no way to reach it, and the
assistant tells you to "choose YouTube" in an Export page that has no such choice. In the Docker version the Google
sign-in also cannot finish by itself; this plan solves that. You need a Google app of your own, which is free.

Checked on 2026-12-29 against `main` after 0.5.0. Paths marked S are in Scarlet's source (`engine/.scarlet/`, made by
`engine/prepare.sh`); all others are ours. **Nothing was run and no Google account was used**: the parts marked
"check" below must be tried by hand.

**First step, before any code:** `docs/design/00_plan.md:308` lists "Drive or YouTube" under "Never", and
`docs/design/07_upstream_and_ai_media_plan.md:887` and `:920` repeat it. The owner asked for plans for the features we lack,
which is not yet a decision to lift that rule: ask them first. If they agree, task 1 changes the plan, as the repo's rule
requires before changing direction.

## What exists today

### The engine: all of the upload (S)

- **Routes**, `apps/server/src/routes/youtube.ts:38-93`: `GET /settings/youtube`; `PUT /settings/youtube/config`;
  `POST /settings/youtube/connect`, `/cancel`, `/disconnect`; `GET /projects/:id/youtube/chapters?version=`;
  `POST /projects/:id/youtube/publish`; `GET /projects/:id/youtube/uploads`; `GET /youtube/uploads/:id`;
  `POST /youtube/uploads/:id/cancel`. All but the chapters need the editor token.
- **Client methods**, `packages/shared/src/client.ts:1371-1405`: `youtubeStatus`, `youtubeUpdateConfig`,
  `youtubeConnect`, `youtubeCancelConnect`, `youtubeDisconnect`, `youtubeChapters`, `youtubePublish`,
  `youtubeUploads`, `youtubeUpload`, `youtubeCancelUpload`. Shapes: `packages/shared/src/youtube.ts`.
- **Events**, `packages/shared/src/wsEvents.ts:82-83`: `youtube.connection.updated`, `youtube.upload.updated`.
- **Publishing**, `apps/server/src/services/youtubePublish.ts:283`: checks the channel is the one shown
  (`expectedChannelId`), renders the whole edit or reuses a finished render, uploads in 8 MiB pieces that resume, goes on
  after a restart (`:358`), and allows one upload per project. It refuses `<` and `>`, and a description over 5,000
  **bytes** (`:271-281`).
- **Chapters**, `services/youtubeKit.ts:351`: the timeline's `chapter` markers, else the transcript, else changes of clip.
  Starts at 0:00 with at least 10 seconds between them for videos of 35 s or more (`:201-243`). The upload does **not**
  add them to the description; the page must.
- **Error sentences**, `services/youtubeErrors.ts`: daily limit, no channel, API turned off, too large, and more.
- **Keys at rest:** `<data>/library/youtube-auth.json`, encrypted, with its key in `youtube-auth.key` beside it, both
  readable by the owner only (`apps/server/src/paths.ts:76-82`).
- **Google app:** a source build has no usable app of its own: the built-in client has an empty secret
  (`services/youtubeClient.ts:15-19`), so the status says `configSource: "none"` until a client id and secret are saved.
  Never use Scarlet's client id.

### Ours: nothing blocks it, except the sign-in in Docker

- The proxy adds the editor token, and the import guard stops only path keys and `/api/settings` itself
  (`crates/cutroom-server/src/import_guard.rs:27-29`), so the page can call every route above today.
- Engine telemetry is off (`crates/cutroom-engine/src/launch.rs:42`), so its "upload finished" report is not sent.
- **The chat's offer is half done.** `lib/chat/messages.ts:73` and `components/chat/MessageList.svelte:52-56` already show
  "Open export" for the engine's offer, linking to `/p/{id}/export`. The page has no YouTube card, so the sentence
  "Choose YouTube in Export to review and start the upload." (S `packages/mcp/src/workspace-tools.ts:1479`) leads nowhere.
  The event does not say whether YouTube was meant, except in that sentence.
- **The Docker problem.** (`<loopback>` below is the IPv4 loopback address, spelled as in `redirectUri` in S
  `youtubeAuth.ts`.) Google sends the browser to `http://<loopback>:<random port>/oauth/youtube/callback`, where the
  engine listens *inside the container* (S `services/youtubeAuth.ts`, `startYouTubeConnect`). The user's browser is on
  another machine, or outside the container, so it shows "can't connect" and the sign-in runs out after 5 minutes. In the
  desktop app the browser and the engine share the machine, and it works.
- `frontend/src/routes/p/[id]/export/+page.svelte:71-100` is the page the card goes on.
- Our CSP allows pictures from `'self'`, `blob:` and `data:` only, so the channel's picture from Google will not load.

## Design

### Finishing the sign-in in Docker

| Way | Verdict |
| --- | --- |
| **A. Paste the address back.** The browser ends on a page that cannot open; the user copies its address into OpenCutRoom, and cutroom hands the code to the engine's listener inside the container | **chosen** |
| B. Google's code-on-another-device flow | [Allowed scopes](https://developers.google.com/identity/protocols/oauth2/limited-input-device) are `youtube` and `youtube.readonly`, not `youtube.upload`: it would ask for the right to manage the whole channel, and needs a new token flow patched into the engine |
| C. A web client with an https address of the owner's | needs a domain and a certificate, plus an engine patch; most home installs have neither |
| D. Publish the listener's port | the port is random, and 5673 is the only host port (CLAUDE.md) |

A needs no engine patch and keeps PKCE, the `state` check and the narrow scopes. It is not Google's removed
"copy this code" method: the redirect is still the [loopback address](https://developers.google.com/identity/protocols/oauth2/native-app)
Google recommends for desktop clients; only its last hop is made by hand.

**New route:** `POST /api/youtube/finish-sign-in { "address": "http://<loopback>:41234/oauth/youtube/callback?state=…&code=…" }`

1. Read the engine's `GET /settings/youtube`. Not `connecting`: 409, "Start the sign-in again."
2. Take the port from the `redirect_uri` **inside the engine's own `authUrl`**. It must be `http`, host `<loopback>`, path
   `/oauth/youtube/callback`. Nothing in the pasted text ever chooses a host, port or path.
3. From the pasted address take only `state`, `code`, `scope` and `error`. At most 4 KiB in all. A pasted address whose
   path differs is refused with "Copy the whole address from the page that did not open."
4. `GET` the listener with those, 30 s, no redirect, answer thrown away.
5. Read the status again and answer with it (never the code).

It lives in `crates/cutroom-server/src/wire/youtube.rs`. The contract gets this one route; the rest stays the engine's.

### Google account setup (docs page, and a short version in the card)

Read on 2026-12-29:

1. At [Google Cloud](https://console.cloud.google.com/), make a project and turn on **YouTube Data API v3**.
2. Set up the consent screen. [User type](https://support.google.com/cloud/answer/15549945):
   - **Personal**: only the Google account that made it. No review, no warning screen, no 7-day limit. Right for one
     person. It cannot be changed later.
   - **External, In production**: other accounts can sign in. Shows "unverified app" until Google verifies it; at most 100
     people over the project's life.
   - **External, Testing**: the sign-in **ends after 7 days**. Avoid.
3. Make an OAuth client of type **Desktop app**. Copy its id and secret into OpenCutRoom.

**Review.** None for the owner's own use ([when verification is not needed](https://support.google.com/cloud/answer/13464323)).
Google would have to verify the app only if OpenCutRoom shipped one Google app for everybody; this plan does not.

**Limits.** [100 uploads a day](https://developers.google.com/youtube/v3/determine_quota_cost) per Google project, one unit
each; more needs an [audit](https://developers.google.com/youtube/v3/guides/quota_and_compliance_audits). A channel that
is not verified by phone takes videos [up to 15 minutes](https://support.google.com/youtube/answer/71673).

**A change to know about:** from 2020 a new Google project could only upload private videos until it was audited. YouTube
[ended that on 2026-11-02](https://developers.google.com/youtube/v3/revision_history). Older guides, and models trained
before then, say otherwise. The same entry makes `public` the default when no visibility is sent. The engine always sends
one (S `services/youtubeUpload.ts:56`), and ours is private.

### Settings: a card "YouTube"

In `routes/settings/+page.svelte`, after Exports. States from `youtubeStatus()`:

- **No Google app** (`configured: false`): the three steps above, fields **Client id** and **Client secret**, **Save**.
- **Ready:** **Connect YouTube**, and **Change the Google app**.
- **Connecting:** **Open Google's sign-in** (a link with `rel="noreferrer"`, new tab) and, under it, "When Google is done,
  your browser may show a page that can't be opened. That is expected. Copy its whole address and paste it here." with a
  field, **Finish**, and **Cancel**. The desktop app shows the field too, under "Did it not come back by itself?".
- **Connected:** the channel's name and handle as text (no picture), **Disconnect**.
- **Needs reconnecting:** the engine's sentence and **Connect again**.

### Export: a card "YouTube"

`components/export/YouTubeExport.svelte`, after `CustomExport`. Not connected: one line and a link to Settings. Connected:

- **Channel:** "To: name (handle)".
- **Title:** the project's name, at most 100 characters.
- **Description:** a text area with a counter in **bytes** of 5,000.
- **Chapters:** a tick **Add chapters** and the list from `youtubeChapters`. On, `chaptersText` is put at the end of the
  text that is sent, after an empty line, and counted. YouTube needs [at least three, from 0:00, each 10 seconds or
  longer](https://support.google.com/youtube/answer/9884579); with fewer the tick is off and says why. A link says that
  chapter markers on the timeline set these, and that the assistant can add them (`skills/chapters`).
- **Who can see it:** Private (default), Unlisted, Public. Public asks once more in a `ConfirmDialog`.
- **Realistic AI-made pictures or sound:** see J2.
- **Quality:** Delivery or Best, as `CustomExport` words them.
- **Upload to YouTube**, then the phase in words (Making the video, Uploading 40%), **Cancel**, and at the end **Open in
  YouTube Studio** and **Watch**. Earlier uploads of the project are listed under it, newest first, at most 10.

The upload lives in the engine, so the page may be closed; on return the card finds it through `youtubeUploads`.

### Chat

- The link becomes `/p/{id}/export#youtube` when the offer's text says YouTube, else as now. Match on the word
  "YouTube" in an event that `offersExport` already accepted; a wrong guess only scrolls to the wrong card.
- Use `exportOfferRange` (S `packages/shared/src/tasks.ts:818`) for `?in=&out=` as well: it is there and unused today.
- The reply's words "press Open Export" fit our button "Open export".

## Tasks

Standards for every task: `cargo fmt`, `clippy -D warnings`, no `unwrap` outside tests, a timeout on every call;
`npm run check`, Vitest, knip; hooks on the touched files. A test is written first and seen to fail.

### 1. Change the plan

- `00_plan.md` §6: "Drive or YouTube" becomes "Drive"; add under "Added after 0.1" that the owner cleared upload to
  YouTube, with the date and a link to the issue. Correct the two lines in plan 07.

### 2. Close the new secret files to the assistant

- The two files hold a channel's sign-in once somebody connects one. Add `engine_data_dir()/youtube-auth.json` and
  `youtube-auth.key` to `private_files` (`crates/cutroom-server/src/assistant.rs:29`) and both paths to
  `docker/claude-managed-settings.json`, beside `library/access-token`: each file is named **twice** there, as a
  `Read(//data/...)` rule and as a `{ "path": ..., "mode": "deny" }` entry for the shell.
- Tests (unit): extend `the_desktop_assistant_is_closed_to_every_file_that_holds_a_key`. The test at
  `crates/cutroom-server/src/lib.rs:548` compares the managed settings with `private_files` (read what it covers), and
  `tests/shell/test_opencutroom.sh:673` counts both forms. See them fail first.
- **This must merge before task 4.**

### 3. The route

- `crates/cutroom-server/src/wire/youtube.rs`, `wire/mod.rs`, `app.rs:48-62` (merge the router).
- Tests (unit), with a fake engine and a fake listener: a good address reaches the listener with exactly the four values;
  a pasted address with another host or port still goes to the engine's port; another path is refused; not connecting
  gives 409; a listener that does not answer gives a sentence within the limit; the code appears in no log or answer.
- Contract: `cargo test -p cutroom-server the_committed_openapi_contract_is_current` twice, then `npm run gen:api`.

### 4. Settings card

- `components/settings/YouTubeCard.svelte`, with a small state class `lib/youtube/connection.svelte.ts` that reads the
  status and follows `youtube.connection.updated` through `lib/engine/events.svelte.ts` (sent only to the editor's own
  sockets, S `apps/server/src/ws.ts:143`; it names no project, so no subscription is needed). Also read the status every
  5 s while connecting: a socket that dropped would leave the card waiting.
- Validate the engine's status with `YouTubeConnectionStatus`. `authUrl` is shown as a link only when it starts with
  `https://accounts.google.com/`.
- Tests (unit, Vitest): each state; the secret field is empty after saving; Finish sends the pasted text.

### 5. Export card

- `components/export/YouTubeExport.svelte`, `lib/youtube/upload.svelte.ts` (start, follow, cancel) and
  `lib/youtube/words.ts` (byte count, joining the chapters, the `<` and `>` rule, the reason chapters are off).
- Send `expectedChannelId` always: another tab may have changed the channel.
- Tests (unit): bytes are counted, not letters ("é" is 2); chapters go last after one empty line; 5,001 bytes with
  chapters cannot be sent; two chapters turn the tick off; Public asks first; a running upload is found on opening.

### 6. Chat link

- `lib/chat/messages.ts`, `MessageList.svelte:54`. The export page scrolls to `#youtube` after its data loads: the card is
  not in the page when the browser looks for the hash.
- Tests (unit): the three links (plain, with a range, YouTube).

### 7. Browser test (e2e)

- `frontend/e2e/youtube.spec.ts`: with `page.route` answering `/engine/api/settings/youtube*` and the publish and uploads
  routes, connect by pasting, fill the card, upload, see done; at desktop size and 430 px. The engine takes other Google
  addresses only from its own tests (S `context.ts:205`), so a fake Google behind the real engine is not possible without
  a patch.
- One step against the **real** engine, with no Google app: the card shows the setup steps.

### 8. Docs

- New page `docs-site/docs/user-guide/youtube.md` (setup, connecting, chapters, limits), linked from `exports.md`.
  `getting-started/comparison.mdx:39` says YouTube upload is only in Scarlet: correct it. `installation/security.md`: what
  goes to Google. `operations/backup-restore.md`: a backup now holds the channel's sign-in. `api-reference/routes.md`.

## Security and privacy

- **What leaves the machine:** the finished video, title, description and chapters to YouTube, only after **Upload**. The
  channel's name and handle come back. Chapter titles can come from speech: they are shown before sending.
- **Keys:** the Google client secret and tokens stay in the engine's encrypted store. The page sends the secret once and
  never reads it. Our route never logs the pasted text.
- **Request forgery:** the new route sits behind the session like the rest of `/api`; the engine checks `state` in
  constant time; steps 2 and 3 keep pasted text from choosing where a request goes.
- **The assistant cannot upload.** S `workspace-tools.ts:1442` says so, and the routes need the editor token. Do not add a
  tool for it.
- **Bounds:** the pasted text 4 KiB, 30 s for the listener, 5 minutes for the sign-in (the engine's).

## Done when

1. In the Docker version, opened from another computer, a channel is connected by pasting the address.
2. A 1-minute project with three chapter markers arrives on the channel as **Private**, with chapters that work.
3. Closing the page mid-upload and opening it again shows the same upload; restarting the app carries on with it.
4. The chat's "Open export" after "publish this to YouTube" lands on the YouTube card.
5. The assistant's shell cannot read `youtube-auth.json` or its key, in Docker and on the desktop.
6. Both hook stages and `scripts/e2e.sh` pass on the merged tree.

**Needs a person and a real account:** 1, 2 and 3, on a test channel. Also to check there: that a **Personal** app may
have a Desktop client with the two YouTube scopes, that the refresh still works after more than 7 days, and what the
sign-in looks like in the desktop app. No test in the repo can show these.

## Traps

- **All green and it never worked.** With `page.route` the browser test never meets Google. Only "Done when" 1 and 2 count.
- Testing the sign-in with the browser on the Docker host proves nothing: the loopback address there is still not the container's.
- A sign-in made with a "Testing" app works for a week and then ends.
- The description's limit is in bytes; a counter of letters passes tests written in English and fails for an emoji.
- `youtubeChapters` is for one version. Ask for the version that is uploaded, and again when it changes.
- The engine sends category 22 (People & Blogs) and "not made for kids" always (S `youtubeUpload.ts:53-57`). Say so on
  the card: "not made for kids" is a legal statement by the uploader.
- An upload counts against the day even when the video is deleted later.

## Judgement calls for the owner

- **J1. Paste the address (A), or ask for wider rights with a code (B)?** Recommended: A.
- **J2. The "altered or synthetic" label.** YouTube [asks for it](https://support.google.com/youtube/answer/14328491) when a
  realistic scene was generated or music made by a model is the main focus, and OpenCutRoom makes both. The API has
  `status.containsSyntheticMedia`; the engine does not send it. Recommended: a small engine patch (one optional field in
  `YouTubePublishRequest`, stored with the upload and passed in `startSession`), with a tick that starts on when the
  timeline uses a generated file. Without the patch: a line after the upload that says to set it in Studio. The patch is a
  feature, which the owner cleared (build plan §7); offering it to Scarlet needs a separate OK.
- **J3. Made for kids.** Recommended: put it in the same patch as a question with no default. Cheap once J2 is done.
- **J4. A shared Google app for all users?** Recommended: no. It needs Google's verification, a public privacy page and a
  secret in a public image.
- **J5. Captions, thumbnail, playlist, a publish time?** Recommended: later. The engine has none of them, and captions
  need the wider `youtube.force-ssl` right.
