# Import footage from Google Drive

Size: L\
Depends on: nothing

## Summary

You will be able to press **Google Drive** in the media panel, sign in to Google, choose videos, sound and pictures there,
and have them downloaded to your server and added to the project. Downloads can be paused, go on after a restart, and show
how far they are. OpenCutRoom can see only the files you choose, never the rest of your Drive.

Today footage in Drive has to be downloaded and uploaded again by hand. Scarlet's engine can already do the import, but it is
switched off in our build: it needs a Google app of your own (free, about 15 minutes, once) and a sign-in that works when the
server is another machine than your browser.

## What exists today

**Scarlet's engine has the whole import.** (built source in `engine/.scarlet`)

Routes, for the page's own token only (`apps/server/src/routes/connectors.ts`), all under `/connectors/google-drive`:

| Route | What it does |
| --- | --- |
| `GET /status` | `{configured, connected, connecting, account?, pickedIds?, needsReconnect?, error?, allowLinked}` |
| `POST /connect` `{link?}` | starts a sign-in, gives `{authUrl}` |
| `POST /cancel`, `POST /disconnect` | |
| `POST /search` `{query?, pageToken?}` or `{pickedIds}` | `{files: [{id, name, size, resourceKey?}], nextPageToken?}` |
| `GET /projects/:id/imports` | the downloads that are not finished: `{id, name, size, received, state, error?}` |
| `POST /projects/:id/imports` `{files: [{importId, id, resourceKey?, name, size}]}` | 1 to 100 files, 202 |
| `POST /projects/:id/imports/:importId` `{action}` | `pause`, `resume` or `cancel` |

- Types: `packages/shared/src/connectors.ts`. The engine client has no calls for them.
- Access (`apps/server/src/services/googleDriveAuth.ts`): the scope is `drive.file` alone. The sign-in page is also Google's
  file picker (`trigger_onepick`, `allow_multiple`), with PKCE. Tokens are stored encrypted in the engine's library as
  `google-drive-auth.json`, with the key beside it in `google-drive-auth.key`.
- Downloads (`services/googleDrive.ts`, `services/connectorImports.ts`): one at a time, resumed where they stopped, checked
  against size and checksum, only video, sound and picture files. They survive a restart. Google's error texts are not passed
  on, because they can hold private names.
- There is **no event** for progress; Scarlet's page asks every 900 ms while something is active. A finished file joins through
  `media.updated` like any import.

**What blocks it for us:**

1. **No Google app.** The engine reads `SCARLET_GOOGLE_DRIVE_CLIENT_ID` and `SCARLET_GOOGLE_DRIVE_CLIENT_SECRET`, both or
   neither. Scarlet's own are not in a source build, so `status` says `configured: false`.
2. **The way back from Google.** The engine listens on a free port of *its own* loopback address and gives Google that as the
   redirect. In the desktop app that is the user's computer and works. **In Docker it is inside the container, and the user's
   browser may be on another machine: the redirect reaches nothing.** This is the real work of this issue.
3. Our proxy blocks none of these routes: the bodies hold no path (`crates/cutroom-server/src/import_guard.rs`).

**Google's documentation** (read 2026-12-29)

- [Picker for desktop and mobile apps](https://developers.google.com/workspace/drive/picker/guides/desktop-mobile-picker):
  `prompt=consent` and `trigger_onepick=true` are required; only the `drive.file` scope is allowed; the answer has
  `picked_file_ids` and `code`. The Google Picker API has to be enabled.
- [OAuth for desktop apps](https://developers.google.com/identity/protocols/oauth2/native-app): the loopback redirect is the
  recommended one for desktop apps on macOS, Linux and Windows. The old "copy this code" way (out-of-band) is no longer
  supported.
- [Drive scopes](https://developers.google.com/workspace/drive/api/guides/api-specific-auth): `drive.file` is not sensitive and
  needs only the basic verification.
- [Refresh tokens](https://developers.google.com/identity/protocols/oauth2) and
  [publishing status](https://support.google.com/cloud/answer/15549945): with status **Testing**, sign-ins end after **7 days**,
  and only up to 100 named test users can sign in.

## Design

### The Google app: what the owner sets up

This goes into the documentation as steps. Each server owner makes their own app; we ship no client id or secret (J1).

1. In the Google Cloud console, make a project.
2. Enable two APIs: **Google Drive API** and **Google Picker API**.
3. Set up the consent screen: user type **External** (or **Internal** with a Workspace account), the scope
   `https://www.googleapis.com/auth/drive.file` and no other.
4. While testing, add your own Google account as a test user. To avoid signing in again each week, press **Publish app**. The
   scope is not sensitive; Google says such apps need only the basic verification. **Not checked by us: whether a published,
   unverified app of this kind shows a warning at sign-in.** The first real sign-in answers that; write it down.
5. Create credentials: **OAuth client ID**, type **Desktop app**. Not "Web application": that type refuses the engine's
   loopback redirect.
6. Put the client ID and secret into `.env` by hand (or the secret into a file, with the `_FILE` form) and restart:

```text
CUTROOM_GOOGLE_DRIVE_CLIENT_ID=
CUTROOM_GOOGLE_DRIVE_CLIENT_SECRET=
```

### Handing them to the engine only

`Config` (`crates/cutroom-core/src/config.rs`) reads both; the secret joins `SECRET_VARS`, so it has a `_FILE` form.
One without the other is a configuration error at the start, with a clear message. `launch::engine`
(`crates/cutroom-engine/src/launch.rs`) adds them to `env` as the two `SCARLET_` names. **Never to `launch::agent`**: the
assistant host must not get them. Children do not inherit `CUTROOM_*` (`child_env_remove`), so the only road is this one. Do
not put the `SCARLET_` names into `docker-compose.yml`: every child would inherit them.

`EngineLaunch` (`crates/cutroom-engine/src/supervisor.rs:33`) derives `Debug`, which would print `env`, and with it the secret.
Before adding it, write `Debug` by hand so that it shows only the names in `env`, with a test that the value is not in it.

### Signing in when the browser is somewhere else

Two new routes, `crates/cutroom-server/src/api/google_drive.rs`:

**`POST /api/google-drive/connect`** `{link?}` gives `{auth_url, finish: "automatic" | "paste"}`

- Calls the engine's `/connect`. Checks the answer before passing it on: `https`, host `accounts.google.com`; its
  `redirect_uri` is `http`, a loopback address and the path `/oauth/google-drive/callback`. Anything else is a 502: the pinned
  engine has changed, and guessing would be wrong.
- Keeps the redirect's port and the time in `AppState`, one sign-in at a time; a new one replaces the old, as in the engine.
- `finish` is `automatic` in the desktop app (`crate::mode(&config) == Mode::Desktop`) and `paste` otherwise.

**`POST /api/google-drive/finish`** `{address}` gives 204

- The user signs in and chooses files in a new tab. Google sends that tab to an address that does not open. The user copies the
  address from the address bar and pastes it into our dialog.
- We parse the address (at most 16 KiB), require the callback path, and take **only** the query values `code`, `state`,
  `scope`, `error` and `picked_file_ids`. The request to the engine goes to the loopback address with **the port we kept**.
  The host and port the user pasted are never used: otherwise this route would be a way to make the server call any address.
- A direct client (no proxy), no redirects followed, 60 seconds: the engine speaks to Google during this call.
- The engine answers with an HTML page and status 200 whether it worked or not. Throw the page away, read
  `/connectors/google-drive/status`, and give 204 or its `error` as a 400. A 400 from the callback: "That address belongs to
  another sign-in. Start again." Nobody listening, or no sign-in kept: "The sign-in has ended. Start again." (it lasts 5
  minutes).
- **The address holds a one-time code.** Never log it, not in a trace span, not in an error. PKCE makes a stolen code useless
  without the engine's verifier; still, treat it as a secret.

*Rejected:*

- a "Web application" client with a redirect to our own page: Google wants `https` and a public name there, which most home
  servers lack, and the engine's fixed redirect would need a patch
- publishing the callback port from the container: it is a new free port at each sign-in, port 5673 is our only one, and it
  would not help a browser on another computer
- Google's device sign-in for televisions: it has no file picker
- a service account: it sees no personal Drive

An alternative that needs no code belongs in the documentation: mount Drive into the media folder with a tool such as
[rclone](https://rclone.org/drive/) and import by path. That gives the tool the access the user grants it, which may be the
whole Drive.

### What the user sees

- **Google Drive** in the media panel, beside **Library** and **Sounds**. The dialog has four states:
  1. *Not set up*: what is missing and a link to the documentation page.
  2. *Not connected*: "Sign in and choose files. OpenCutRoom sees only what you choose." and **Continue with Google**. A new
     tab opens. In the web app the dialog then says: "1. Sign in and choose your files. 2. The tab ends on a page that does
     not open. That is expected. 3. Copy its whole address and paste it here." with a field and **Finish**.
  3. *Chosen*: the files with names and sizes, all ticked, the total, and **Add to project**. **Choose more files** goes back to
     Google.
  4. *Search*: files chosen earlier can be found again by name (the engine's `/search`), or by pasting a Drive link.
- Downloads show in the media panel as rows with progress, **Pause**, **Resume** and **Cancel**, and the reason when one failed.
- **Settings** gets a card "Google Drive": the account and **Disconnect**. "Disconnect" stops the downloads and deletes the
  sign-in; files already added stay.
- `allowLinked` is about linked computers, which OpenCutRoom does not have (`proxy.rs` refuses `/devices`): show nothing of it
  and never call `/linked`.

Opening the tab: call `window.open('', '_blank')` in the click itself, then set its address when the answer is there, or
browsers block it. In the desktop app `on_new_window` (`apps/desktop/src-tauri/src/window.rs`) hands the address to the system
browser, but an empty window has none: there, open it with the address after the answer. Test this in the desktop app.

### On the page

- `frontend/src/lib/drive/api.ts`: our two routes through the generated client; the engine's routes with `sessionFetch`, the
  way `frontend/src/lib/styles/api.ts` does it, each with a timeout.
- `frontend/src/lib/drive/drive.svelte.ts`, class `DriveImports`: status, chosen files, downloads. It asks every second while
  a download is `queued` or `downloading`, or a sign-in is waiting; otherwise not at all, except when the dialog opens, the
  page becomes visible or the event `project.subscribed` comes. One request at a time.
- `importId` is a `crypto.randomUUID()` made **once per chosen file** and kept for a retry: the engine uses it to add a file
  only once.

## Tasks, in order

### Task 0. Prove the sign-in with a real account (needs the owner)

Before building the page: with a Google app made by the steps above and a throwaway stack, call the engine's `/connect`, sign
in, copy the address of the tab that did not open, and send its query to the loopback port from inside the container. **If
Google does not get that far, stop: the design has to change.** Write down the warning screens seen.

### Task 1. Configuration

- `config.rs`, `launch.rs`, `docker-compose.yml`, `.env.example`, `docker/claude-managed-settings.json`,
  `crates/cutroom-server/src/assistant.rs`.
- The sign-in files of the engine join `private_files` in `assistant.rs` (`google-drive-auth.json`, `google-drive-auth.key`
  under `engine_data_dir()`), so the assistant cannot read them, and both lists in `claude-managed-settings.json`.
- Tests first (tier `unit`, inline):
  - `the_images_claude_rules_deny_every_secret_of_the_web_build` (`crates/cutroom-server/src/lib.rs`) goes red as soon as
    `SECRET_VARS` and `private_files` grow, and green with the JSON file
  - `launch.rs`: the engine gets both names; the agent's `env` has neither
  - `config.rs`: one without the other is an error that does not hold the value

### Task 2. The two routes

- `api/google_drive.rs`, registered in `api/mod.rs`; the kept sign-in in `state.rs`; the forwarding in its own module
  `crates/cutroom-server/src/google_drive.rs`, so the handler stays thin.
- `openapi.json`, then `npm run gen:api` in `frontend/`.
- Tests first (tier `unit`), with a fake engine and a fake callback server on loopback, as in the tests of
  `image_generation.rs` and `app_tests.rs`:
  - an address with another host and port still goes to the kept port, and nothing reaches a second server the test starts
  - an extra query value is not passed on; a wrong path, 17 KiB, or no sign-in kept is refused
  - a redirect from the callback is not followed
  - an `auth_url` for another host is a 502
  - the callback says 200 but the status has an `error`: the route answers 400 with it
  - with `trace::tests::capture`, no log line holds the code
  - without a session: 401

### Task 3. State on the page

- `frontend/src/lib/drive/`. Tests first (tier `unit`): asks only while something is active and stops after; a retry uses the
  same `importId`; more than 100 chosen files are sent in groups; a lost connection does not clear the list.

### Task 4. The dialog, the rows and the card

- `frontend/src/lib/components/drive/DriveDialog.svelte`, `DriveDownloads.svelte`, and
  `frontend/src/lib/components/settings/DriveCard.svelte`; `MediaBin.svelte` and the settings page. Reuse `Modal`,
  `ConfirmDialog`, `ErrorState`, `formatBytes`, and the `progress` class.
- e2e, new `frontend/e2e/google-drive.spec.ts` (tier `e2e`), with `page.route` for `/engine/api/connectors/**` and
  `/api/google-drive/**` as `styles.spec.ts` does for studies: not set up; signing in with a pasted address; a refusal shown in
  the dialog; two files added; pause, resume, cancel; disconnect. One test without stubs: the stack has no Google app, so the
  dialog says it is not set up.

### Task 5. Documentation

- New `docs-site/docs/integrations/google-drive.md`: the setup steps, the paste step with the reason, the 7 days, rclone.
- `docs-site/docs/user-guide/media.md` ("Add files"), `docs-site/docs/configuration/environment-variables.md`,
  `app-settings.md`, `docs-site/docs/api-reference/routes.md`, `docs-site/docs/operations/troubleshooting.md` ("Google Drive
  signs out after a week"), `docs-site/docs/getting-started/comparison.mdx` (it names Drive as something only Scarlet has).

## Security and privacy

- **What leaves the machine:** the sign-in and requests to Google. Nothing of a project is sent. Footage comes in only.
- **Where keys live:** the client secret in `.env` or a file; the tokens in the engine's library, encrypted, with their key
  beside them. That protects against a glance, not against someone who has the data folder, and **backups hold both**. Say so on
  the documentation page.
- The assistant gets neither the client secret nor the token files, and the engine refuses these routes to a running task. Do not
  add a tool for them to `cutroom-mcp`.
- **The pasted address is untrusted input.** The rules above (only the kept port, only named values, no redirects, a size limit)
  are the point of the route and each has a test.
- File names from Drive are untrusted text: escaped, never `{@html}`.
- Bounds: 100 files a request, one download at a time (the engine), 60 seconds for finishing, 30 for the other calls. The
  engine checks the free space.
- An imported file is transcribed like any other. With a cloud transcriber its sound goes there; the dialog says so.

## Done when

- Without a Google app, the dialog says what is missing, and nothing else in the app changes.
- With one, in Docker, from a browser on another computer: sign in, choose two videos, paste the address, and both are in the
  project and play.
- A download goes on after `./opencutroom.sh restart`.
- Disconnecting removes the sign-in; the files stay.
- The logs at `debug` level hold no code, token or secret.
- All `unit` tests, `npm run check` and `scripts/e2e.sh e2e/google-drive.spec.ts` pass.

**Needs a real account:** task 0, the full run above, the desktop app (automatic finish), a file of several GB with a pause, and
a sign-in more than 7 days old with status Testing. Stubs prove none of these.

## Traps

- **All green with stubs while no one can sign in.** Only task 0 and the real run count for the sign-in.
- Testing on the server itself with the engine outside Docker makes the automatic way work and hides the whole problem.
- The callback answers 200 for failures too. Read the status.
- `pickedIds` belongs to the last sign-in and is lost when the engine restarts. Read the files at once and keep them on the page.
- `drive.file` finds only files chosen before. An empty search is normal; say "Choose files in Google Drive first".
- Google documents such as Docs or Sheets have no size and are not media; the engine leaves them out. Say when fewer files come
  back than were chosen.
- Choosing more files signs in again; with another Google account the engine refuses. Show its words.
- The engine's messages may say "in Settings", so the settings card has to exist from the first release.
- A new pin of Scarlet can change the callback. The checks in `/connect` turn that into a clear error; keep them strict.

## Judgement calls for the owner

- **J1. One Google app for all users of OpenCutRoom?** It would spare everyone the setup, but the secret would sit in a public
  image, and one abused installation could get the app blocked for all. *Recommendation:* each owner makes their own.
- **J2. Is pasting an address good enough?** It is unusual, and it is the only way without a public `https` name or an engine
  patch. *Recommendation:* yes, with clear words; the desktop app needs none of it.
- **J3. Client ID and secret on the Settings page.** The engine reads them when it starts, so saving would have to restart it,
  which stops renders. *Recommendation:* `.env` only at first.
- **J4. Is it worth it now?** It is the largest of these plans and helps only people with footage in Drive. *Recommendation:* do
  it last, and put the rclone paragraph into the documentation right away.
