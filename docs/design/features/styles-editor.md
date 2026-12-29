# Create, edit, delete and share styles on the Styles page

Size: L\
Depends on: nothing

## Summary

A style is a saved look: captions, instructions, transitions, graphics, sounds and colour. You will be able to make one on
the Styles page, change its words, caption look, transitions and colour by hand, ask the assistant to change it, make it
the default, copy it, delete it, and save it to a file or load one from a file.
Today the page only lists saved styles. A new one comes from a study or from asking the assistant in a project, and
nothing on the page can change, remove, export or import one.
The engine has a route for all of it.

## What exists today

`S` is `engine/.scarlet` (Scarlet v0.1.1683, MIT, built by `engine/prepare.sh`). Lines are at our commit `2181242`.

### In the engine

| Need | Route (`S apps/server/src/routes/styleGuides.ts`) | Client method (`S packages/shared/src/client.ts`) |
| --- | --- | --- |
| List, read one | `GET /style-guides` :70, `GET /style-guides/:id` :180 | `styleGuides` :982, `styleGuide` :988 |
| Create | `POST /style-guides` :84 | `createStyleGuide` :994 |
| Change | `PUT /style-guides/:id` :190 | `updateStyleGuide` :1010 |
| Delete | `DELETE /style-guides/:id` :205 | `deleteStyleGuide` :1013 |
| Ask the assistant | `POST /style-guides/:id/edit` :212 | `editStyleGuide` :1016 |
| Save to a file | `GET /style-guides/:id/export` :185 | `exportStyleGuide` :991 |
| Load from a file | `POST /style-guides/import-file` :92 | `importStyleGuideFile` :997 |
| Attach or remove a file | `POST` :389, `DELETE` :453 on `/assets` | `uploadStyleGuideAsset` :1023, `deleteStyleGuideAsset` :1037 |

Read in its source (`S packages/shared/src/styleGuides.ts`, `S apps/server/src/services/styleGuides.ts`):

- `StyleGuideRecord` (`:276`): `name` (a slug, `^[a-z0-9][a-z0-9-]*$`), `description` (1024), `instructions` (128 KiB),
  `captionStyle`, `isDefault`, `assets`, `preview`, `transitions` (32), `graphics` (64), `sounds` (64), `shots`, `colorLook`.
  Limits are exported as `STYLE_GUIDE_LIMITS` (`:12`).
- **PUT keeps the fields it is not sent.** Lists are saved whole. `null` clears `captionStyle` and `colorLook`.
  With `baseUpdatedAt`, a style saved again meanwhile answers 409 `style_guide_changed`.
- A taken name is 409 `style_guide_exists`. Setting `isDefault` takes it from the other style.
- **Delete is final**: the record goes and its folder of files with it (`services/styleGuides.ts:255`). There is no Trash.
- **Export** gives `{definition}`: settings, the preview and as many attached files as fit the size budget, as base64. The
  still of a saved shot and the video it came from are left out (`portableShots`). Files that do not fit are left out
  without a word: compare the exported `assets` with the style's to say so.
- **Import** takes a multipart `file` up to 5 MB. It answers `{imported: false}` for a file that is not a style. With
  `styleGuideId` it updates that style. Assets get new ids.
- The assistant's change runs outside any project, one at a time per style (409 `style_guide_edit_running`).
  `GET /style-guides/:id` lists those runs in `edits`. `style_guide.updated` and `.deleted` come over the socket.

### Do the proxy and the guard let it through?

Yes, with two limits (`crates/cutroom-server/src/import_guard.rs`, `proxy.rs`):

- A JSON body is held to 2 MiB (`BODY_MAX`, `import_guard.rs:22`); the engine itself takes 32 MiB for a style. **So the page
  sends only the fields that changed**, never a whole record. Graphics can hold 256 KiB of HTML each, 64 of them.
- `importStyleGuideFile({path})` names a file on the server and is held to the media folders. Use the upload form (a
  `Blob`), which streams through.

No Rust change, no new `/api` route, no engine patch.

### In our page

| File | Now |
| --- | --- |
| `frontend/src/routes/styles/+page.svelte` | reads the list once; shows studies, a project's style, the list |
| `frontend/src/lib/components/styles/StyleList.svelte` | read only: preview, `@name`, Default chip, description, saved shots |
| `frontend/src/lib/components/styles/ProjectStyle.svelte` | picks a style for a project |
| `frontend/src/lib/styles/styles.ts` | `projectStyleText`: a project's pick is *text* naming `@name` and `styleGuideId` |
| `frontend/src/lib/styles/api.ts` | the one route the client lacks |
| `frontend/src/lib/components/inspector/CaptionSection.svelte`, `ColorField.svelte`, `NumberField.svelte` | caption controls for a clip |
| `frontend/src/lib/inspector/captions.ts` | `StyleChange = Partial<CaptionStyle>`, `withAlpha`, `splitColor` |
| `frontend/src/lib/components/inspector/TransitionSection.svelte` | transition kinds and lengths for a clip |

## Design

### The list

- Header buttons: **New style**, **Load from a file**.
- A card opens `/styles/<id>`. The card's menu (`components/ui/Menu.svelte`): **Make default** / **Stop using as default**, **Copy**,
  **Save to a file**, **Delete**.
- The list follows `style_guide.updated` and `style_guide.deleted` through `engineEvents`.

### New style

A dialog with **Name** and **What is it for?**. The name is turned into a slug as you type ("Family Films" → `family-films`)
and shown as `@family-films`. It opens the new style's page. A taken name is said under the field.

### One style: `/styles/[id]`

A page with sections. Each saves on its own with its own **Save**, disabled until something changed, and sends only its
own fields with `baseUpdatedAt`. Sections, in order:

1. **About.** Name, description, default switch.
2. **Instructions.** A large text box, plain Markdown shown as text, with a count near the limit. Hint: "The assistant reads
   this in every project that uses the style."
3. **Captions.** Font, weight, size, colour, background, outline, shadow, position, alignment, width, capitals, highlight of the
   spoken word, entrance: every field of `CaptionStyle` (`S packages/timeline/src/timelineSchema.ts:324`) except
   `backdropBlur` and `borderRadius`, which go under **More**. A field can be "Not set", which leaves it to the project.
   A small sample line drawn with CSS shows the effect, marked "Roughly how it looks".
4. **Transitions.** A list: name, kind, length, when to use it, default. Add, change, remove. Kinds from
   `StyleGuideTransitionType`; `sting` and `pack` entries are shown and can be removed, not made here.
5. **Colour.** Name, notes and the ten sliders of `StyleGuideColorAdjustments` (`:238`) with `NumberField`. A LUT, a grade or
   reference pictures already in the look are kept and named, not edited here.
6. **Graphics and sounds.** Shown with name, kind, use and, for a sound, **Play**. Remove, rename, change the "when to use it"
   words. New graphics come from the assistant. HTML is never run in our page (see Security).
7. **Files.** What is attached, with size. Add (font, logo, picture, LUT, sound), remove. Removing one that a graphic, sound
   or colour look uses asks and names what uses it.
8. **Ask the assistant.** A text box, the model picker and **Ask**; under it the last run's state and answer. While a run works,
   the sections above are read-only and say why: the run saves whole lists made from the copy it read, so a hand edit
   meanwhile would be lost.

**Saved shots** stay where they are on the list page.

Leaving with unsaved changes asks (`beforeNavigate`,
<https://svelte.dev/docs/kit/$app-navigation#beforeNavigate>).

A 409 `style_guide_changed` keeps what was typed and says "This style was changed meanwhile", with **Load the new version**.

### Copy

Read the style, `createStyleGuide` with a free name (`<name>-copy`, `-copy-2`) and the portable fields. Attached files are not
copied by create, so for a style with files use export then import of the same definition under the new name. If the
definition is over 5 MB, say that the files were left out. Never the default.

### Save to a file, load from a file

- File name `<name>.style.json`, made in the browser from the answer
  (<https://developer.mozilla.org/en-US/docs/Web/API/URL/createObjectURL_static>); revoke the URL after.
- If some attached files were left out: "Saved without 2 files that are too large: logo.mov, intro.mp4."
- **Load from a file** uses `FilePicker` with `accept=".json,application/json"`. Over 5 MB is refused before sending.
  `{imported: false}` → "That file is not a style." The engine picks the name from the file; if it is taken it answers 409
  `style_guide_exists`: offer **Load as a copy** (rewrite `name` in the parsed definition) or **Replace @name**
  (`styleGuideId`), which asks first.
- After loading, open the style's page with a notice: "This style came from a file. Read its instructions before you use it:
  the assistant follows them."

### Delete

`ConfirmDialog`: "Deletes @name with its files. This can't be undone. Save it to a file first if you may want it back."
The dialog lists the projects that use it. Finding them means reading each project once, so do it when the dialog opens,
with a limit of 100 projects, and say "Could not check every project" past it. For each project that uses the style,
offer one ticked box, **Also take it off these projects** (`clearProjectStyle` in `lib/styles/api.ts`).

### Rename

A project's pick names the style as `@old-name` together with its id. The assistant is told to open the style by name, so
after a rename the old words mislead it. On a rename, rewrite the pointer in the projects that use it with
`projectStyleText` and `saveStyleGuide`, as `ProjectStyle.svelte` does. If one fails, say which.

### Reused, copied, new

- Reused: `Menu`, `Modal`, `ConfirmDialog`, `FilePicker`, `Segmented`, `NumberField`, `ColorField`, `toast`, `nextChoice` and
  `ModelPicker` from the chat.
- `CaptionSection.svelte` works on a clip of the open timeline. Move its fields into a component that takes a
  `Partial<CaptionStyle>` and an `onchange`, and use it in both places. Do not write a second set of caption controls.
- Copied from Scarlet: nothing. `S apps/web/src/pages/StyleGuidePage*` is React and a reference only.

## Tasks

`frontend/src/**/*.test.ts` is tier `unit`, `frontend/e2e/**` is tier `e2e` (`scripts/guards/tiers.toml`); no new tier line. Watch each
new test fail first.

1. **Style logic.** New `lib/styles/edit.ts`: `slugOf(text)`, `freeName(name, guides)`, `changes(before, draft)` (only what
   changed, `null` for a cleared look, always `baseUpdatedAt`), `leftOut(definition, guide)`. Test `edit.test.ts`: accents and
   symbols in names, an empty slug, nothing changed sends nothing, an unchanged list is never sent.
2. **List that follows changes.** New `lib/styles/guides.svelte.ts` (load, follow events, sorted); the page and `ProjectStyle` use
   it. Test `guides.svelte.test.ts` with stubbed events.
3. **New, copy, default, delete.** `components/styles/NewStyleDialog.svelte`, `StyleMenu.svelte`, `DeleteStyleDialog.svelte`;
   `lib/styles/uses.ts` (`projectsUsing(id)`, bounded and one read at a time). Tests: `styles.page.test.ts` and `uses.test.ts`.
4. **Files.** `lib/styles/file.ts` (`download`, `load`). Test `file.test.ts`: too large, not JSON, not a style, a taken name.
5. **Shared caption fields.** Pull `CaptionFields.svelte` out of `CaptionSection.svelte`. First add a test to
   `ClipInspector.test.ts` that pins today's caption edits, then move the code; the test must stay green.
6. **The style page.** `routes/styles/[id]/+page.svelte` and `components/styles/edit/{About,Instructions,Captions,Transitions,
   Colour,Parts,Files}.svelte`, each under its own heading. `currentEntry` already maps `/styles/...` to Styles; add the
   case to `navEntries.test.ts`. Tests: one per section, that Save sends only that section's fields.
7. **Ask the assistant.** `components/styles/edit/AskAssistant.svelte`, following the run through `task.updated` and the style through
   `style_guide.updated`. Test: read-only while a run works, 409 `style_guide_edit_running` in words. Say what leaves the
   machine with a cloud model, as `framesNotice` does for a study.
8. **Rename follows into projects.** `lib/styles/uses.ts` `renameInProjects`. Test: a project with its own pasted guide is left alone.
9. **e2e** in `styles.spec.ts`: make a style on the page, set instructions and a caption colour, reload, both are there; save it to
   a file, delete it, load the file, the same values are back; delete one that a project uses and the project has no
   style. One pass at 430 px. Loading a file that is not a style shows the words.
10. **Docs:** `docs-site/docs/user-guide/styles.md` (make, change, share, default, delete; what a file holds; the warning about
    styles from others) and its first paragraph, which says the page only shows what is saved. `CHANGELOG.md`.

Lanes: 1 to 4 together; 5 alone (it touches the inspector); 6 to 8 after both; 9 and 10 with 6.

## Security and privacy

- **A style from a file is untrusted.** Its instructions go into the assistant's prompt, and its graphics are HTML that the engine
  draws. The page shows instructions, names, notes and rules as text only, never `{@html}`, never as Markdown turned
  into HTML. It does not run a graphic's HTML: use the engine's still (`GET /style-guides/:id/graphics/...` thumbnail,
  `S .../styleGuides.ts:478`) as an `<img>`, or a name with no picture. No `iframe`.
- The engine checks the file's shape on import and renames its files. The page adds the size check and does not parse further than
  the name.
- A saved file holds the style's words and attached files. It holds no footage stills and no project names (`portableShots`).
  Say so in the docs.
- Nothing leaves the machine except with **Ask the assistant** and a cloud model, which the notice says.
- Bounds: 5 MB a file, `STYLE_GUIDE_LIMITS` on every field, one save at a time per section, the 100-project limit above.

## Done when

- [ ] A style can be made, changed, copied, made default and deleted without the assistant.
- [ ] Save sends only what changed, and a style changed elsewhere meanwhile is never overwritten silently.
- [ ] A style saved to a file and loaded on another install has the same instructions, captions, transitions, colour and files.
- [ ] Renaming or deleting a style leaves no project pointing at a name that is gone.
- [ ] Everything works with the keyboard and at 430 px.
- [ ] `npm run check`, `npm test`, `npm run build`, the hooks and `scripts/e2e.sh` pass.
- **Needs a real model:** one **Ask the assistant** ("make the captions larger and yellow"), and one edit in a project that uses a
  hand-made style, to see that the captions follow it.
- **Needs a person:** judge the caption sample against a rendered frame.

## Traps

- **T1. The 2 MiB limit.** Sending the whole record works in every small test and fails for a style with graphics, with "That request
  is too large." Test `changes()` for it.
- **T2. `updatedAt` moves with every save**, the assistant's and preview renders included. After each save take the new
  record from the answer, or the next section's save is a 409 against yourself.
- **T3. Partial caption styles.** A field that is absent and a field at its default are different: absent follows the project.
  Do not fill defaults in through `CaptionStyle.parse`.
- **T4. Transitions refer to graphics and sounds by id.** Removing a graphic must remove or change the `sting` that uses it in the same
  save, or the style keeps a dead link.
- **T5. Default moves.** Making one style the default changes another record too; both arrive as events.
- **T6. `source` and `shots` are not ours to send.** Leave them out of every PUT: an old `shots` list would delete newer shots
  and their pictures.
- **T7. Names in `/` and `@`.** A study saves a style *and* a skill of the same name. Renaming or deleting the style does not touch the
  skill: say so in the delete dialog when a skill of that name exists.
- **T8. Copy through import** gives new file ids; do not compare ids in the test, compare names and sizes.

## Judgement calls for the owner

- **J1. Editing graphics' HTML by hand.** Recommendation: leave it to the assistant.
- **J2. Kits** (a style, its skills, transitions and LUTs in one file; `S apps/server/src/routes/kits.ts`). Import takes only a server
  path, and it is a bigger format. Recommendation: a later issue.
- **J3. A preview picture for hand-made styles.** Only the assistant draws one today. Recommendation: leave it out; show the caption
  sample on the card when there is no preview.
- **J4. Undo for a deleted style.** The engine has none. Recommendation: the dialog's advice to save a file is enough.
