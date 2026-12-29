# Back up one project, and share styles and skills as a kit

Size: L\
Depends on: nothing

## Summary

You will be able to save one project with all its footage as a single file, download it, and open it again on the same or
another OpenCutRoom as a new project. You will also be able to pack your styles, skills, transitions and colour looks
into one small "kit" file for another editor, and to look through a kit somebody gave you before taking anything from it.
Today `./opencutroom.sh backup` saves the whole installation at once and stops the app while it does; there is no way to
save or move one project, and no way to share a style except by hand. The engine under OpenCutRoom can already do both;
what is missing is our page, and a safe way for files to get in and out of the server.

Checked on 2026-12-29 against `main` after 0.5.0. Paths marked S are in Scarlet's source (`engine/.scarlet/`, made by
`engine/prepare.sh`); all others are ours. Nothing was run. The two halves are separate: part A (projects) and part B
(kits) can be two lanes and ship apart. Part B is much the smaller.

## What exists today

### Projects, in the engine (S)

- **Routes**, `apps/server/src/routes/projectBackups.ts`:

| Route | What it does |
| --- | --- |
| `GET /projects/:id/backup` | `{ mediaCount, mediaBytes, projectBytes, exportBytes, exportName? }` |
| `POST /projects/:id/backup { folder, includeExport, jobId? }` | 202 `{ jobId }`; copies into a new folder inside `folder` |
| `POST /projects/restore { folder, jobId? }` | 202 `{ jobId }`; makes a new project |
| `GET /project-backups/:jobId` | `{ copied, total, result?, error? }` |
| `DELETE /project-backups/:jobId` | cancels |

  At most three run at once; a finished one is forgotten after 15 minutes (`:26-37`). `ScarletClient` has no methods for
  them.

- **The copy**, `apps/server/src/services/projectBackup.ts`: a folder `<name> — Backup XXXXXX/` with `project.scarlet`
  (an index with a checksum, `:204-215`), `Files/` and, if asked, `Export/`. Every file is hashed while it is copied.
  Linked originals are copied in. It refuses when the project changes meanwhile, when the disk is too small, and when
  `folder` lies inside the engine's library (`:40-48`).
- **A restore** checks every record and hash, makes the project "<name> (restored)" with **new ids** (`:286-329`) and
  returns `{ projectId, name }`. It does not say which old id became which.
- A project that uses a colour look or transition that has been deleted cannot be backed up: `missing_lut`,
  `missing_pack` (`services/backupAssets.ts:42-43`).

### Kits, in the engine (S)

- `apps/server/src/routes/kits.ts`: `GET /kits/library`, `GET /kits/export?name&items&preferences` (a download),
  `POST /kits/inspect { path }`, `POST /kits/import { path, digest, choices, preferences }`, `GET /kits/history`,
  `POST /kits/history/:id/undo { items }`. Client methods: `packages/shared/src/client.ts:961-978`.
- Shapes: `packages/shared/src/kits.ts`. A plan item is `new`, `same`, `update` or `conflict` (`:81-95`); actions are
  `add`, `replace`, `skip` (`:78`). `withNeeded` (`:64`) adds what a chosen item uses. `digest` ties the import to what
  was reviewed.

### Ours

- **What blocks it.** Through the proxy a path must lie in a media root, `<data>/imports` or `<data>/generated`
  (`crates/cutroom-server/src/import_guard.rs:47-52`, `folder` and `path` are both checked, `:27`). So:
  - *Backing up from the page:* the media roots are read-only in Docker, and the other two are not places for backups.
    It needs a server job of ours, which calls the engine directly (`EngineClient::call`,
    `crates/cutroom-engine/src/client.rs:79`).
  - *Restoring from a media folder* would pass the guard today. *From an upload* it needs a route of ours.
  - *Kit export* works through the proxy today. *Kit inspect and import* need the file on the server first.
- **The job pattern to copy:** `crates/cutroom-server/src/wire/exports.rs` (`register`, `Control`, `start`) and
  `crates/cutroom-engine/src/exports/` (`check_output_dir`, `cancellable`; names in `names.rs`). Page side:
  `lib/api/jobFollower.svelte.ts`, `components/export/JobStatus.svelte`, `HandoffExport.svelte`.
- `components/projects/ProjectCard.svelte` has one button, Delete. `routes/+page.svelte` has the header actions.
- Free space: `has_room` in `crates/cutroom-suite/src/net.rs:10` (crate-private, `fs4`).
- **Not in the engine's backup, because it is in our own store:** takes, library links, media facts, sound facts and the
  job list (`crates/cutroom-core/src/store/`). They hang on ids that change on restore.
- The whole-install backup packs `/data` without a few caches (`opencutroom.sh:22`), so project backups kept under
  `/data/exports` would be packed again inside it.

## Design

### Part A: one project

**Where backups are kept:** `<exports folder>/project-backups/` (`config.exports_dir`,
`crates/cutroom-core/src/config.rs:142`). The engine's folder stays as it is, so it can also be copied by hand from the
host. No new setting.

**One file for the browser: tar, made while it downloads.** The backup is a folder of any size. Packing it into a file
first would need the space twice.

| Format | Verdict |
| --- | --- |
| **tar, not compressed** | chosen: sizes stand before each file, so it can be written and read as a stream, both ways, with no extra disk; Linux, macOS and Windows 10 or later open it with the `tar` they come with |
| zip | needs its sizes first or a second pass; as a stream some programs cannot open it, and its index is at the end, so an upload must be stored whole before it is unpacked |
| tar.gz | hours of work on video that cannot get smaller |

Crate: [`tar`](https://docs.rs/tar/0.4.47) `=0.4.47` on a blocking thread, joined to the response with
[`tokio_util::io::SyncIoBridge`](https://docs.rs/tokio-util/latest/tokio_util/io/struct.SyncIoBridge.html) (feature
`io-util`) over a `tokio::io::duplex`. Read its docs for the pinned version before use. The length of the whole file is
worked out first (512 bytes a header, padding, long-name records) and sent as `Content-Length`, so a broken download shows
as broken. If the sum proves fragile, leave the header out and end a failed stream with an error, never quietly.

**Routes (ours):**

| Route | Meaning |
| --- | --- |
| `GET /api/projects/{pid}/backup` | sizes before starting, and whether a finished video can go in |
| `POST /api/projects/{pid}/backup { include_export }` | job `project_backup`; result `{ id, name, bytes }` |
| `GET /api/project-backups?limit&cursor` | the backups on the server, newest first |
| `GET /api/project-backups/{id}/download` | the tar |
| `DELETE /api/project-backups/{id}` | removes that folder |
| `POST /api/project-backups/{id}/restore` | job `project_restore`; result `{ project_id, name }` |
| `PUT /api/project-backups/upload?name=` | a tar as the body; unpacked while it arrives; answers with `{ id, name, bytes }` |

- `id` is the folder's name encoded as unpadded URL-safe base64. It is decoded, then must equal the name of a real folder
  directly inside `project-backups/` that holds `project.scarlet`. No path is taken from a request.
- An uploaded backup lands in the same list, so "restore an uploaded one" and "restore one from here" are one thing.
- The engine's job is told to stop when ours is cancelled (`DELETE /project-backups/:jobId`). Pass our own `jobId`, so
  an answer that got lost can still be followed. Poll every second.

**What the user sees:**

- **Project card:** the Delete button becomes a `Menu` (`components/ui/Menu.svelte`): **Back up**, **Delete**.
- **Back up dialog:** "Holds the timeline with its history, the footage (12 files, 3.4 GB), notes and chat." A tick
  "Include the finished video (400 MB)" when there is one. **Start**, progress, **Cancel**, then **Download** and "It is
  also kept on the server". It says what is left out: "Not kept: the list of takes and the links to your library. Files
  made by takes are kept when they are in the project."
- **Projects page header:** a new button **Backups**, opening a dialog: the list (name, date, size, **Open as a new
  project**, **Download**, **Delete**) and **Add a backup file**. After opening: a link to the new project.
- One line in the dialog: "These are on the same disk as your projects. Download one, or copy the folder, to be safe if the
  disk fails."

### Part B: kits

**Routes (ours):** `PUT /api/kits/upload` stores the body as `<data>/imports/kits/<uuid>.scarlet-kit` and answers
`{ path }`; `DELETE /api/kits/upload/{uuid}` removes it. Inspect and import then go through the engine proxy with that
path, which lies in an allowed root. Files older than a day are removed at each upload and at start
(`crates/cutroom-core/src/sweep.rs`). At most 2 GiB.

**What the user sees:** the Styles page gets **Share a kit** and **Open a kit**.

- *Share:* a name; tick lists for Styles, Skills, Transitions and Colour looks (`kitChoices`), where ticking a style also
  ticks what it uses (`withNeeded`) and says so; notes from the engine's flags (`localFiles`: "names a folder on this
  computer"; `fonts`: "needs these fonts"). **Save the kit** is a link to `kitUrl`.
- *Open:* choose a file, then a review. Each item has its state in words (New, Same as yours, Newer version, You have
  another by this name) and a choice Add, Replace or Skip. For a skill or style that differs, both texts side by side.
  Then **Add to my library**, the count, and **Undo** from `kitHistory`.
- *Preferences:* offered one by one, none ticked. `taskModels` is never offered, on either side: see Security.

**Copied from Scarlet:** nothing. Its dialogs are React. For the two texts, first try showing them side by side; if a
comparison is wanted, S `apps/web/src/lib/textDiff.ts` has no framework in it and may be copied into
`frontend/src/lib/kits/` with the MIT notice and the header naming path and tag (`engine/` has the copy check).

## Tasks

Standards for every task: `cargo fmt`, `clippy -D warnings`, no `unwrap` outside tests, `forbid(unsafe_code)`,
`thiserror`, bounds and timeouts, thin handlers; `npm run check`, Vitest, knip; hooks on the touched files. A test is
written first and seen to fail.

### A1. The archive, as a small module of its own

- `crates/cutroom-engine/src/backups/archive.rs`: `pack(folder, writer)` and `unpack(reader, new_folder, max_bytes)`.
- `unpack` never calls the crate's own `unpack`. It walks the entries and takes only regular files and folders; refuses
  links, devices, absolute names, `..`, backslashes, drive letters, control characters, names over 255 bytes, more than
  64 levels, more than 200,000 entries and anything twice. Files are made with `create_new`, mode 0600. The outermost
  folder's name is dropped; ours is used.
- It stops when free space falls under 1 GiB (move `has_room` to `cutroom-core`; do not copy it) or `max_bytes` is passed.
- On any failure the new folder is removed. It works in `.incoming-<uuid>` and is renamed at the end, so a half upload
  never shows in the list.
- Tests (unit): round trip with a name of 200 letters, an accent and an empty file; one test for each refusal, each with a
  tar made by hand in the test; a file cut off half way; a declared size larger than the body.
- `cargo deny` with the new crate; `NOTICE` and the licence build pick it up (`scripts/licenses/third_party.sh`).

### A2. The jobs

- `crates/cutroom-engine/src/backups/mod.rs`: `run_backup`, `run_restore`, `list`, `remove`; both jobs follow the
  engine's job and turn `copied / total` into progress. Kinds `project_backup` and `project_restore`, one at a time each,
  12 hours. `check_output_dir` on the folder first.
- The engine's sentences are passed on through the same one-line rule as elsewhere. For `missing_lut` and `missing_pack`
  add: "Put it back under Styles, or remove it from the clips that use it."
- Tests (unit, fake engine as in `exports/fake.rs`): progress; our cancel reaches the engine's `DELETE`; an engine that
  restarts (404 on its job) ends the job with a sentence; an error is passed on; a folder that is not a backup is not in the
  list; an `id` that decodes to `../x`, `a/b` or an empty name gives 404.

### A3. The routes

- `crates/cutroom-server/src/wire/backups.rs`, `app.rs:48-62`, `wire/mod.rs`. The upload reads the body as a stream; check
  that no body limit or timeout layer in `app.rs` cuts a long one (media uploads already stream through the proxy,
  `proxy.rs:94`). One upload at a time: 409 otherwise.
- Download: `Content-Disposition: attachment` with `filename*`, `application/x-tar`, `nosniff`, no compression: add the
  type to the ones `delivery.rs:36-39` leaves alone.
- Tests (unit): sign-in is needed; a second upload gets 409; the download's length equals its header.
- Contract: `cargo test -p cutroom-server the_committed_openapi_contract_is_current` twice, then `npm run gen:api`.

### A4. The page

- `components/projects/BackupDialog.svelte`, `BackupsDialog.svelte`, `lib/backups/api.ts`, `ProjectCard.svelte`,
  `routes/+page.svelte`. Upload with `XMLHttpRequest` for progress if the repo has no upload helper with progress; look in
  `lib/media/` first.
- Tests (unit, Vitest): the menu; the sentence with sizes; the finished-video tick only when there is one; the list pages.

### A5. Browser test (e2e)

- `frontend/e2e/project-backup.spec.ts`: a project with a clip, a cut and a LUT; back up; download; delete the project; add
  the file; open it; the new project has the same clips and plays a frame. At desktop size and 430 px.

### B1. Kit upload

- `crates/cutroom-server/src/wire/kits.rs`; the sweep. Tests (unit): the file lands inside an allowed root (`import_roots`);
  the size limit; the old-file rule.

### B2. Kit pages

- `components/kits/{ShareKit,OpenKit,KitItem,KitHistory}.svelte`, `lib/kits/`, `routes/styles/+page.svelte`.
- Tests (unit): choosing a style chooses its skill; a conflict starts as Skip; `taskModels` is in no request; the digest
  of the review is the one sent; the uploaded file is removed at the end and on cancel.

### B3. Browser test (e2e)

- `frontend/e2e/kits.spec.ts`: make a style, share it, delete it, open the kit, add it, undo.

### Docs

- New page `docs-site/docs/user-guide/backup-and-share.md`; `operations/backup-restore.md` (when to use which, and that the
  whole backup also packs project backups: see J2); `styles.md`; `api-reference/routes.md`;
  `getting-started/comparison.mdx` if it names backups or kits.

## Security and privacy

- **Nothing leaves the machine** by itself. A project backup holds the footage, transcripts, notes and the chat with the
  assistant: the dialog says so before the download, because people send such files to others.
- **An uploaded archive is hostile until proven otherwise.** The rules in A1 are the wall; the engine then checks the index,
  the hashes and every record. Checksums find damage, not a forger.
- **An uploaded kit** has text that becomes instructions to the assistant. The review must show the whole text of a new
  skill, not only its name, with: "A skill tells the assistant what to do. Read it before you add it." New skills from a
  kit start as Add only after that text was on screen.
- **`taskModels`** could move work to a paid or cloud model. It is not exported, not offered and not sent.
- **Bounds:** entries, name lengths, depth, sizes and free space as listed; one upload at a time; lists paged.
- **Secrets:** a project backup holds no key or sign-in. Check it: a test looks for `providers.json`, `youtube-auth` and
  `access-token` in a made backup.

## Done when

1. A project with a grade, a LUT, captions and two mixes, backed up, downloaded and opened on a **second, empty** install,
   looks the same: same clips, mixes and history, and one export of each that matches by eye and length.
2. Cancelling a backup of several GB leaves no folder behind, on the server or in the engine's list.
3. A tar with a link or `../` in it is refused and nothing is written outside `project-backups/`.
4. A kit made on one install brings a style and its skill to another, and Undo takes both away.
5. Both hook stages and `scripts/e2e.sh` pass on the merged tree.

**Needs a person or real data:** 1 with a real project of tens of GB, for time and disk; opening the downloaded file with
Windows Explorer and macOS Finder.

## Traps

- **Restoring on the same install proves little:** the footage, LUTs and packs are still there, so a file missing from the
  backup is not noticed. "Done when" 1 needs an empty second install.
- `folder` must exist before the engine is asked, and must be outside `<data>/library`.
- The engine forgets a finished job after 15 minutes. Read the result as soon as it ends.
- `— Backup XXXXXX` has a long dash and the project's own letters in the name. Encode it for headers and ids, and test it.
- `<data>/imports` is an *import* root: any page call may read files there through the engine. Never put project backups in
  it, or a kit's neighbours.
- A restored project's takes list is empty. Without the sentence in the dialog this looks like lost work.
- A browser may keep a failed download as a whole file when no length was sent.

## Judgement calls for the owner

- **J1. Bring takes along?** Recommended: not now. The engine does not return its map of old to new ids, so it needs an
  engine patch. The files themselves are in the backup.
- **J2. Leave project backups out of the whole backup?** Recommended: yes, `--exclude=./exports/project-backups`, with a
  sentence in the docs. Otherwise each project is packed twice.
- **J3. Delete old project backups by themselves?** Recommended: no. Show the total size in the list instead.
- **J4. Restore straight from a mounted media folder** (a NAS)? Recommended: later. The guard allows it, but it needs a
  folder picker; copying the folder into `project-backups/` works from the first day.
- **J5. File extension.** Recommended: `.tar`, so people can look inside. `.scarlet-kit` stays for kits, so they also open
  in Scarlet.
