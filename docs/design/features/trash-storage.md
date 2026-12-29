# Get deleted projects back, and see and clear caches

Size: M\
Depends on: nothing

## Summary

When you delete a project it goes to the Trash for 30 days. You will be able to open the Trash, see when each project
goes for good, bring one back, or delete it now.
You will also see how full the disk is, how much space each project and its preview files take, and clear those preview
files when you need room. Your original footage in the media folders is never touched.
Today the page says a project "moved to the Trash", but nothing shows the Trash, and nothing shows or clears caches.
The engine already does all of it; this is page work.

## What exists today

`S` is `engine/.scarlet` (Scarlet v0.1.1683, MIT, built by `engine/prepare.sh`). Lines are at our commit `2181242`.

**The engine has every route, and nothing of ours blocks them.** `crates/cutroom-server/src/import_guard.rs` checks JSON
bodies for file paths and guards `/settings`; the bodies here hold only ids, dates and scope names. **No Rust change, no
new `/api` route, no engine patch.**

| Need | Engine route | Client method (`S packages/shared/src/client.ts`) |
| --- | --- | --- |
| List the Trash | `GET /trash?sizes=1` (`S apps/server/src/routes/history.ts:45`) | `trash({sizes: true})` :1283 |
| Bring a project back | `POST /projects/:id/restore` (`history.ts:63`) | `restoreProject` :1286 |
| Space, disk and what can be cleared | `GET /storage` (`S .../routes/storage.ts:21`) | `storage()` :1296 |
| Clear caches, or delete for good | `POST /storage/cleanup` (`storage.ts:102`) | `cleanStorage` :1311 |
| Size of each project and its caches | `GET /projects` → `sizeBytes`, `cacheBytes` (`S packages/shared/src/api.ts:215-218`) | `projects()` :103 |

How the engine behaves, as read in its source:

- **Trash.** `TrashedProject`: `id`, `name`, `deletedAt`, `purgeAt`, `busy`, and with sizes `bytes` and `estimated`.
  `purgeAt` is 30 days after `deletedAt` (`S apps/server/src/services/trash.ts:11-20`); the engine deletes by itself then.
- **Restore** resumes imports, previews and transcripts. A project not in the Trash is a 404.
- **`GET /storage`** gives per project: `busy`, `missingSource`, `deletedAt`, and **lists of file names** for four kinds of
  cache (`segments`, `renders`, `proxies`, `unusedGraphics`; `S packages/shared/src/storage.ts:26`), and `disk` with
  `freeBytes`, `totalBytes` and `low` (under 10 GB, `S .../services/storage.ts:36`).
  **It gives no byte sizes per cache kind.** Scarlet measures those in its desktop shell, which we do not have. The total
  per project is `cacheBytes` on the project summary. The page shows that, and never invents a split.
- **`POST /storage/cleanup`** takes `{kind: "cache" | "trash", projects: [{id, deletedAt}], scopes?, force?}`. `deletedAt` is
  `null` for a cache clean and the listed date for the Trash; if it no longer matches, 409 `storage_changed`. It answers
  only `{projects: n}`, not the bytes freed.
- **Refusals:** 409 `storage_busy` (work under way), 409 `storage_source_missing` (its footage is offline, so the previews
  could not be made again), 409 `storage_protected` (another project uses its media). One bad project refuses the whole
  request, since they are checked in one transaction (`storage.ts:102-140`).
- **What a cache clean removes:** preview segments, assembled previews and finished export files no longer needed,
  playback copies, graphic drafts no version uses. Files still needed for a render, a save or an upload are kept. All of
  it is made again on demand, which costs time.
- **`force`** on the Trash stops running work on those projects first.
- The engine already trims playback files by itself to a budget. So this page is for "I need room now", not upkeep.

Ours: `frontend/src/routes/+page.svelte` deletes with `ConfirmDialog` ("It moves to the engine's Trash") and a toast.
`toast.success(text, action)` takes an action button (`lib/stores/toast.svelte.ts`). `formatBytes`, `formatDate` and
`plural` are in `lib/format.ts`. Nothing reads `/trash` or `/storage`. The films folder (finished exports copied out of the
engine), `./opencutroom.sh backup` files and the generation takes are outside the engine and are not counted here.

## Design

### Undo right after a delete

The toast after a delete gets an **Undo** action that calls `restoreProject` and reads the list again. This is the most
common need and costs almost nothing.

### Trash on the Projects page

- In the page's header, a quiet link button **Trash (n)**, drawn when the Trash holds something. It opens `/trash`.
- `/trash` is a page of its own (`routes/trash/+page.svelte`), part of **Projects** in the sidebar: extend `currentEntry` in
  `lib/navEntries.ts`. No new sidebar entry.
- Each row: name, "Deleted 3 Dec", "Goes for good 2 Jan" (within 3 days in the warning tone), size ("about 1.2 GB" when
  `estimated`), **Bring back**, **Delete now**.
- **Delete now** asks: "Deletes Trip and everything the engine made for it: edits, chats, transcripts and copied files.
  Originals in your media folders are not touched. This can't be undone."
- **Empty Trash** in the header asks the same with the list of names (the first 10, then "and 4 more").
- A project marked `busy` shows "The assistant is still working on it". **Delete now** then says "This stops the work first"
  and sends `force: true`; without that sentence, never send `force`.
- Empty state: "The Trash is empty. Deleted projects stay here for 30 days."

### Storage in Settings

A section **Storage** on the Settings page after **Exports**, as `components/settings/StorageCard.svelte`:

1. A line for the disk: "212 GB free of 1.8 TB", with a bar (`<meter>`), and when `low`: "The disk is nearly full. Preview
   files are made smaller or not at all until there is room." Left out when the engine sends no `disk`.
2. The projects by size of their preview files, largest first, six rows and **Show all**: name, "3.4 GB of preview files",
   "12 GB in all", **Clear**. A project with none is not listed.
3. **Clear all preview files**, which asks first and says the total.
4. A line "In the Trash: 2 projects, about 4 GB" with a link to `/trash`.

The words for the editor are **preview files**, not "cache", "segments" or "proxies". The confirmation says: "They are made
again when you open the project, which takes a while. Your edits, footage and exported films stay."

Rows that cannot be cleared are not pressable and say why: "Working now" (`busy`), "Its footage is offline" (`missingSource`).
**Clear all** leaves those out and says how many it left. Because one refused project refuses the whole request, send the
projects one at a time, in order, stop on the first error that is not `storage_busy`, `storage_changed` or
`storage_source_missing`, and report "Cleared 5 projects, 1 was busy".

The section loads on its own and fails on its own, like the others on that page. It reads when it scrolls into view or
is opened, not on every visit: `/storage` lists folders for the whole library.

After a clean, read `projects()` and `storage()` again. `cacheBytes` can lag: the engine keeps measured sizes for up to
5 minutes (`S apps/server/src/services/projectSize.ts:6`). Show cleared rows as "Cleared" until the next visit instead of
a number that looks wrong.

### Reused, copied, new

Reused: `PageShell`, `PageHeader`, `ConfirmDialog`, `EmptyState`, `ErrorState`, `Skeleton`, `toast`, `formatBytes`.
Types come from `@scarlet/shared`. Copied: nothing; `S apps/web/src/components/shell/{TrashView,StorageSettings}.tsx` are
React and serve only as a reference for the wording and the cases. No outside API is used.

## Tasks

Tests under `frontend/src/**/*.test.ts` are tier `unit`; `frontend/e2e/**` is tier `e2e` (`scripts/guards/tiers.toml`). No new
tier line. Watch each new test fail first.

1. **Undo in the toast.** `routes/+page.svelte`. e2e in `projects.spec.ts`: delete, press **Undo**, the card is back.
2. **Trash logic.** New `lib/storage/trash.ts`: `sortTrash` (soonest to go first), `goesIn(purgeAt, now)`, `selectionOf(rows)`
   → `StorageSelection[]` with the `deletedAt` that was shown. Test `trash.test.ts`, with dates around a month's end and a
   `purgeAt` in the past ("Goes for good today").
3. **Trash page.** `routes/trash/+page.svelte`, `components/projects/TrashRow.svelte`, the header link, `currentEntry('/trash')`
   → `/` with its line in `navEntries.test.ts`. Test `trash.page.test.ts`: delete now asks; `force` is sent only for a busy
   project after its warning; a 409 `storage_changed` reads the list again and says "The Trash changed. Check it again."
4. **Refusals in words.** `lib/engine/errors.ts` `BY_CODE`: `storage_changed` → "This changed meanwhile. Check it again.",
   `storage_busy` → "The assistant is working on it. Try again when it is done.", `storage_source_missing` → "Its footage is
   offline. Connect it before you clear its preview files." `storage_protected` keeps the engine's sentence, which says
   what to do. Add the cases to the error tests (`lib/engine/client.test.ts`).
5. **Storage logic.** New `lib/storage/storage.ts`: `rows(projects, storage)` joins summaries and storage by id, sorts,
   marks why a row can't be cleared; `clearEach(rows, clean)` does them in turn and reports. Test `storage.test.ts`:
   joins with one side missing, sorting, a busy project in the middle does not stop the rest, an unknown error does.
6. **Storage card.** `components/settings/StorageCard.svelte`, a section in `routes/settings/+page.svelte`. Test
   `StorageCard.test.ts`: no disk line without `disk`; the low warning; clear asks first; a row turns to "Cleared".
7. **e2e.** New `frontend/e2e/trash.spec.ts`, tagged `@alone` because it reads the whole library: make two projects, delete
   both, bring one back and open it, delete the other for good, it is gone from the Trash. In `settings.spec.ts`: the
   Storage section shows; with a project that was played, clear its preview files and it plays again.
   Run both at desktop size and 430 px.
8. **Docs** in the same change: a new page `docs-site/docs/operations/storage.md` (what takes space, what clearing does, the
   Trash, what is *not* counted: films folder, backups, takes) with its line in `docs-site/sidebars.ts`;
   `configuration/app-settings.md` (Storage section); `operations/troubleshooting.md` ("The disk is full");
   `getting-started/first-project.md` (one line on the Trash). `CHANGELOG.md` under Unreleased.

## Security and privacy

- Nothing leaves the machine.
- Two actions are final: deleting from the Trash and emptying it. Both ask, name what goes, and send the exact `deletedAt`
  the person saw, so a project restored and deleted again meanwhile is not taken by mistake.
- The page never sends a path. It must never offer to delete anything in a media folder: those are mounted read-only and
  the engine only links to them. Files *uploaded* through the page live in the project's own folder and do go with it: the
  confirmation says "copied files" for that reason.
- Do not show file names or folders of caches; the lists from `/storage` stay unread except for whether they are empty.
- Bounds: at most one clean at a time; the button is disabled while it runs; the client's own timeout applies per project.

## Done when

- [ ] A deleted project can be brought back from the toast and from the Trash, with its edits, chats and media.
- [ ] The Trash shows when each project goes for good, and deleting now removes it for good after asking.
- [ ] Settings shows free space and preview files per project; clearing them frees space on the disk and the project still
      plays and exports.
- [ ] A busy project or one with offline footage is never cleared, and says why.
- [ ] `npm run check`, `npm test`, `npm run build`, the hooks and `scripts/e2e.sh` pass.
- **Needs a person:** clear a real project of an hour or more and compare the disk before and after; unmount a media folder
  and see the "offline" words.

## Traps

- **T1. Sizes lag** (above). Do not show freed bytes the engine did not report. "About 3.4 GB" may be said *before*, from
  `cacheBytes`; afterwards say only "Cleared".
- **T2. `cacheBytes` counts more than a clean removes:** waveforms are in it (`CACHE_DIRS`, `projectSize.ts:16`) and are not
  cleared, and protected renders stay. A cleared project may still show some megabytes. Say "preview files", and list a
  row only when `/storage` lists something to clear for it.
- **T3. `kind` and `deletedAt` must agree** or the engine answers 400 `storage_selection`: `null` with `cache`, a date with
  `trash`.
- **T4. The same project twice in one request is a 400.**
- **T5. A project deleted while a picture of it is being made** answers 500 for that picture
  (`frontend/e2e/projects.spec.ts` waits for the poster for this reason). Do the same in the new specs.
- **T6. The other specs leave deleted projects in the Trash** (`Project.remove()`), so never assert "the Trash is empty" in
  e2e; look for the rows by name. **Empty Trash** is covered by a unit test only.
- **T7. Restore of a project whose generated takes are ours.** Takes are kept in our own store by project id. Check that
  they show again after a restore, and note in the pull request what happens to them when a project is deleted for good
  (J3).

## Judgement calls for the owner

- **J1. Where the Trash lives.** Recommendation: a page under Projects, linked only when it holds something, so the sidebar
  stays short.
- **J2. Choosing which kind of preview file to clear.** The engine can do it per kind. Recommendation: leave it out; nobody
  can judge "segments" against "proxies", and there are no sizes per kind to show.
- **J3. Our own leftovers.** Generated takes of a project deleted for good stay in our data folder unless something removes
  them. Recommendation: check in task 7; if they stay, a separate small issue with a sweep in Rust, not part of this one.
- **J4. Should the Trash's 30 days be a setting?** It is a constant in the engine. Recommendation: no.
