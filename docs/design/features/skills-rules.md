# Manage editing skills and approve rules learned from feedback

Size: L\
Depends on: nothing

## Summary

A skill is a written recipe the assistant follows. You will get a Skills page to read every skill, switch one off, mark
favourites, write your own, change one by hand or by asking, see its earlier versions and go back to one.
The assistant also notices standing rules in what you ask ("never cut in the middle of a laugh"). You will see those as
suggestions, and approve, reword or decline each. Nothing is learned without your approval.
Today skills appear only in the message box's `/` menu. The engine already collects the rules, but nothing in our page
shows them, so they wait unseen.

## What exists today

`S` is `engine/.scarlet` (Scarlet v0.1.1683, MIT, built by `engine/prepare.sh`). Lines are at our commit `2181242`.

### Skills in the engine (`S apps/server/src/routes/skills.ts`)

| Need | Route | Client method (`S packages/shared/src/client.ts`) |
| --- | --- | --- |
| List | `GET /skills` :21 | `skills` :884 |
| Read one with history | `GET /skills/:id` :41 → `{skill, versions, edits}` | `skill` :928 |
| Create | `POST /skills` :36 | `createSkill` :925 |
| Change, switch on or off, favourite, rename | `PUT /skills/:id` :47 (`baseVersion`) | `updateSkill` :931 |
| Delete | `DELETE /skills/:id` :77 | `deleteSkill` :937 |
| Ask the assistant | `POST /skills/:id/edit` :84 `{prompt, agent, model}` | `editSkill` :951 |

- `Skill` (`S packages/shared/src/skills.ts:43`): `name` is a slug and also its command; `content` is the whole SKILL.md with its
  header; `enabled`, `favorite`, `version`; `source` is `"bundled"` or `"seed"` while a shipped skill is unedited;
  `bundledName` keeps the name it shipped under.
- Every change of the text makes a new version. There is no "restore" route: going back is saving the old text again, and the engine
  then names it "Restored v3" (`S apps/server/src/services/skills.ts:120`). `versions[].note` says what each changed.
- A change made on an old copy is refused when `baseVersion` is sent. A taken name is 409 `skill_exists`. One assistant change at a
  time: 409 `skill_edit_running`.
- **Edited shipped skills stay as you made them**; later releases leave them alone (`services/skills.ts:200`).
- **A deleted shipped skill stays deleted**: the engine remembers it (`services/skillSeed.ts:187`). Its history goes with it. So
  "delete" for a shipped skill means "never again", with no way back in the page; switching it off is the kind choice.
- Header help is exported by `@scarlet/shared`: `parseFrontmatter`, `skillSummary`, `reviseSkillContent` (`skills.ts:177-215`).

Our own skills (`skills/`, 14 of them) are merged with Scarlet's into one seed folder at each start by
`crates/cutroom-engine/src/skills.rs`. The engine reads them all as `source: "seed"`, so the page cannot tell ours from Scarlet's by
`source` alone.

### Learned rules in the engine

| Need | Route | Client method |
| --- | --- | --- |
| Waiting rules of a project | `GET /projects/:id/learnings` :167 | `learnings(projectId)` :1254 |
| Reword | `PATCH .../learnings/:lid` `{rule}` :187 | `reviseLearning` :1266 |
| Approve | `POST .../learnings/:lid/approve` `{skillId?, resolution?, agent?, model?}` :194 | `approveLearning` :1263 |
| Decline | `POST .../learnings/:lid/decline` :201 | `declineLearning` :1269 |

- `Learning` (`S packages/shared/src/learnings.ts:46`): `rule` (one line, 280 characters), `said` (your words it came from), `learnedFrom`
  (your decisions it came from), `skillId`, `replaces` (what the skill says now that the rule would change), `state`
  (`suggested`, `saving`, `saved`, `declined`), `error`, `clarification` (a question with 2 to 4 answers).
- **Approving starts a model run** that works the rule into the skill. Rules approved for the same skill close together are saved in one
  run. A failed run puts the rule back to `suggested` with `error`.
- With a `clarification`, approving without an answer is 409 `answer_required`; an answer that no longer matches is 409
  `answer_changed`; a skill changed meanwhile is 409 `skill_changed`.
- Rules are **per project**; there is no list for the whole library. The route returns only `suggested` and `saving`.
  `learning.updated` arrives over the socket with a `projectId`.
- Finding rules costs a short model run per request, on the model the request uses. The engine setting `learningChecks` turns it off
  (default on). The page may not write that setting today; its switch belongs to the `assistant-settings` plan.

### Proxy and guard

Every route above passes. The guard (`crates/cutroom-server/src/import_guard.rs`) refuses JSON whose `path`, `paths`, `folder`, `folders` or
`sources` *keys* name files; a skill's text is one string under `content`, so its words are not looked at. JSON bodies are held to
2 MiB, far above any skill. **No Rust change, no new `/api` route, no engine patch.**

### In our page

`lib/chat/chatStore.svelte.ts` reads the skills once per page and again on `skill.updated` / `skill.deleted`; `lib/chat/skillMenu.ts` makes the
`/` list (enabled skills, favourites first). There is no skills page and no reader of `learnings`.
`lib/navEntries.ts` holds the sidebar: Projects, Styles, Settings.

## Design

### Skills page, `/skills`, in the sidebar under Styles

- A search box, a `Segmented` filter **All / Yours / Came with the app / Off**, and the list: `/name`, summary (`skillSummary`), chips
  **Favourite**, **Changed by you**, **Off**. "Came with the app" is `bundledName` set; "Changed by you" is `bundledName` set and
  `source` unset; "Yours" is no `bundledName`.
- Each row: a switch **On**, a star, and the name as a link to `/skills/<id>`.
- Header: **New skill**.
- If rules wait, a banner on top: "3 rules wait for your decision", which opens the Rules tab.

### One skill, `/skills/[id]`

- **About.** Name (its command), summary, on/off, favourite.
- **Instructions.** The text without its header in a large text box, with **Save**. The header (`---` block) is kept as it is except name and
  summary, through `reviseSkillContent`. A **Show the whole file** switch edits the raw text for those who know the format.
- **Ask the assistant.** "Say what to change", model picker, **Ask**. While a run works the text is read-only. The new version appears when
  it is done, with its note.
- **History.** Newest first: version, date, who, note. **View** shows that text beside the current one with changed lines marked;
  **Use this version** saves it as a new version, after asking.
- **Delete**, for your own skills: "Deletes /name and its history. This can't be undone." For a shipped one the button is **Switch off**; delete
  sits behind the menu with the words "It does not come back with updates."

A save on an old copy is refused: keep what was typed, say "This skill was changed meanwhile", offer **Load the new version**.

**Conflicts** (`skill.conflicts`) come from linked computers or from a study's update. We have no linked computers, but a study can make one:
show the two texts side by side with **Keep mine** and **Take the other**, through `settleSkillConflict` (:948), for the whole text
only, not per change.

### Rules

Two places, one component, `RuleCard.svelte`:

1. **In the project's chat.** Under the finished request a rule came from (`learning.taskId`), a card: "Remember this?", the rule, the skill it
   goes into, **Approve**, **Reword**, **Decline**.
2. **On `/skills`, tab Rules.** Every waiting rule by project, with "From Trip: 'keep the laughs whole'". It reads the learnings of each current
   project, four at a time, when the tab opens.

The card, in full:

- the rule, as plain text, and **From what you said** with `said`, or **From 4 cuts you rejected** (`learnedFrom`);
- **Goes into** `/skill`, a select of the enabled skills;
- when `replaces` is set: "Takes the place of:" and the quoted lines. Choosing another skill drops them;
- **Reword**: one line, 280 characters, a count;
- `clarification`: the question and its answers as buttons. An answer previews its rule and replaced lines before it is approved;
- **Approve** says what it costs once: "Uses your model for a moment to write it into the skill." It runs on `nextChoice(...)`, the model the
  chat would use for this project, never another one;
- while `saving`: "Writing it into /family-film". Then the card says "Saved" with **See the change**, which opens the skill's
  history;
- `error`: the reason and **Try again**.

**No approve-all button.** Each rule is read and decided on its own.

### Reused, copied, new

Reused: `Menu`, `Modal`, `ConfirmDialog`, `Segmented`, `Tabs`, `EmptyState`, `ErrorState`, `ModelPicker`, `nextChoice`, `toast`. Imported from
`@scarlet/shared`: `parseFrontmatter`, `skillSummary`, `reviseSkillContent`, the types. Copied: nothing.
Line comparison for the history: `textChanges(a, b)` (`S packages/shared/src/mergeText.ts:55`), which `@scarlet/shared` exports. Do not write or add another. `S apps/web/src/pages/{SkillsPage,
SkillEditorPage}.tsx` are React: a reference for cases and wording.

## Tasks

`frontend/src/**/*.test.ts` is tier `unit`, `frontend/e2e/**` is tier `e2e` (`scripts/guards/tiers.toml`); no new tier line. Watch each new test
fail first.

1. **One skills store.** Move `readSkills` out of `chatStore.svelte.ts` into `lib/skills/skills.svelte.ts` (read once, follow the two events); the
   chat and the new pages use it. `chatStore.skills.test.ts` must stay green unchanged except for its imports.
2. **Skill logic.** New `lib/skills/skill.ts`: `originOf(skill)`, `filterList`, `slugOf` (share it with the styles plan's if that landed),
   `instructionsOf(content)`, `withInstructions(skill, text, summary)`. Test `skill.test.ts`: a header with extra keys keeps them; a
   text with no header gets one; Windows line endings; a summary with quotes and a colon survives a round trip through
   `parseFrontmatter`.
3. **The list.** `routes/skills/+page.svelte`, `components/skills/SkillRow.svelte`, the sidebar entry in `navEntries.ts` with its test. Add an
   icon (`book-open`) to `iconRegistry.ts`. Switches save at once and go back when refused. Test `skills.page.test.ts`.
4. **New skill.** `NewSkillDialog.svelte`: name, "When should the assistant use it?", first instructions. Test: a taken name is said at the
   field.
5. **The skill page.** `routes/skills/[id]/+page.svelte`, `components/skills/{Instructions,History,AskAssistant}.svelte`. Tests: Save sends
   `baseVersion`; restoring sends the old text; a refused save keeps the draft; read-only while a run works.
6. **Conflict from a study.** `components/skills/Conflict.svelte`. Test: both choices send the right body.
7. **Rules store.** `lib/skills/rules.svelte.ts`: read per project, follow `learning.updated` (which needs
   `engineEvents.subscribe(projectId)`), drop `declined` and `saved`. Test `rules.svelte.test.ts`: an event before the read is not lost; four
   reads at a time; one project failing leaves the others.
8. **`RuleCard`** and the Rules tab. Test `RuleCard.test.ts`: every state; choosing another skill hides the replaced lines; an answer is
   sent back exactly as it came; an empty or two-line reword cannot be sent.
9. **Rules in the chat.** `lib/chat/messages.ts` gets an entry kind `rule`; `MessageList.svelte` draws the card. Test in `messages.test.ts`: it follows
   the request it came from, and a rule of a request in another thread is not shown.
10. **Refusals in words.** `lib/engine/errors.ts`: `skill_exists`, `skill_edit_running`, `skill_changed`, `answer_required`, `answer_changed`,
    `learning_settled`.
11. **e2e.** New `frontend/e2e/skills.spec.ts`: make a skill, change it twice, go back to the first version, reload; it is in the `/` menu; switch
    it off and it is not; delete it. Rules need a model, so stand in for `**/engine/api/projects/*/learnings*` with `page.route` as
    `styles.spec.ts` does for a study: approve, reword, decline, answer a question. One pass at 430 px. Delete what the test made in
    `finally`: skills are for the whole install.
12. **Docs.** `docs-site/docs/user-guide/editing-with-the-assistant.md`: the Skills section, and a new "Rules it learns from you". If that page grows too
    long, a new `user-guide/skills.md` with its line in `docs-site/sidebars.ts`. `CHANGELOG.md`.

Lanes: 1 to 6 (skills) and 7 to 9 (rules) can run side by side once 1 is merged.

## Security and privacy

- **Skills and rules steer the assistant.** A rule is written by a model that read your words, transcripts and file names, so it is untrusted
  text. It is shown as text, never as HTML, and never saved without a person approving that exact wording. That is why there is no
  approve-all and no automatic approval.
- The replaced lines and an answer's rule are shown before approval, and the answer is sent back unchanged: the engine compares it.
- With a cloud model, approving or asking sends the skill's text and your quoted words to that provider. The card and the ask box name the
  model with a **Local** or **Cloud** chip (`isLocalAgent`).
- A project pinned to a local model must not fall back to a cloud one: use `nextChoice`, and when it gives nothing, say so and do not send.
- No keys are touched. No outside address is called. No file is read from or written to the server by path.
- Bounds: rule 280 characters; the ask box 4000; four reads at a time; the skills list is read once and shared.

## Done when

- [ ] Every skill can be read, switched off and made a favourite, and the `/` menu follows at once.
- [ ] A skill can be written, changed, brought back to an earlier version and deleted, with nothing lost when two pages change it.
- [ ] A waiting rule shows under the request it came from and on the Skills page; approving, rewording and declining work, and the
      approved rule is in the skill's text with a note in its history.
- [ ] A question about a rule can be answered.
- [ ] `npm run check`, `npm test`, `npm run build`, the hooks and `scripts/e2e.sh` pass.
- **Needs a real model:** say "from now on, always keep two seconds after a joke" in a project; the rule appears; approve it; read the
  skill; make a new edit and see it followed. Decline another and see it stays away.

## Traps

- **T1. The name is in two places:** the record and the header. Rename with `updateSkill({name})` and write the header with `reviseSkillContent`, or the
  two part ways.
- **T2. The list is large** (every skill with its whole text). Do not read it when an editor opens; the chat store waits for the first focus
  of the message box on purpose.
- **T3. `skillId` in a rule may be gone.** Show "a skill that was deleted" and ask for another before Approve.
- **T4. `PUT` keeps the line endings of the old text.** Do not compare texts byte for byte to decide "changed".
- **T5. A skill edit runs in the library's own hidden project,** not in the project you are in. Its `task.updated` has that project id, so the
  chat ignores it: follow `skill.updated` and read `GET /skills/:id` again for the run's end.
- **T6. `learning_check` runs are not requests.** They are side tasks (`isAsideTask`) and must not appear in the chat or the queue.
- **T7. `/highlight-reel` is ours in place of Scarlet's.** Do not label a shipped skill with either name; "Came with the app" is right for both.
- **T8. An update can rename or retire a shipped, unedited skill.** Do not keep ids or names of skills in our own settings.
- **T9. Two skills run differently.** Some skills are guides for a kind of work and are not meant for `/`. `skillEntries` shows every enabled
  one today; do not change that here.

## Judgement calls for the owner

- **J1. A sidebar entry of its own.** Recommendation: yes, **Skills** under Styles: it is a place people come back to.
- **J2. Learned rules on by default?** Each request then costs a short extra model run, today without anything to show for it. Recommendation:
  keep it on once this ships, with the switch from the `assistant-settings` plan shipped in the same release.
- **J3. Getting a deleted shipped skill back.** The engine has no route. Recommendation: offer **Switch off** first and leave delete behind the menu.
- **J4. Importing a skill from a file or a link.** Recommendation: not now. Pasting into **New skill** does it, and makes you read it.
