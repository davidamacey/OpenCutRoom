# Settings for how the assistant works, and what it has used

Size: L\
Depends on: nothing

## Summary

You will be able to choose how often the assistant checks with you, tell it how to write to you, and set how many
requests it works on at once. You can choose which model listens to sound and which watches video when your own model
cannot, and switch suggested follow-ups and learned rules on or off.
A suggested follow-up will appear in the message box after an answer, ready to use with one press.
A usage section will show tokens and an estimated price by project, model and day.
Today none of these has a control. The engine already writes the suggestions and counts the tokens, and nothing shows them.

## What exists today

`S` is `engine/.scarlet` (Scarlet v0.1.1683, MIT, built by `engine/prepare.sh`). Lines are at our commit `2181242`.

### Engine settings: there, but closed to the page

`GET /settings` and `PATCH /settings` (`S apps/server/src/routes/settings.ts:68`, `:109`); client `settings()` and `updateSettings()`
(`S packages/shared/src/client.ts:1350`). Shape: `ServerSettings` (`S packages/shared/src/api.ts`).

| Setting | Values | Meaning |
| --- | --- | --- |
| `checkIn` | `less`, `balanced` (default), `more` | which cuts and repeats it flags for you |
| `talkingToYou` | text, 2000 characters (`TALKING_TO_YOU_MAX`, `api.ts:147`) | how it writes to you, in every project |
| `promptSuggestions` | on (default) or off | a draft for your next message |
| `learningChecks` | on (default) or off | reads requests for standing rules |
| `listening`, `watching` | `auto`, `off`, or one model as `agent:model` | the helper that hears or watches |
| `taskModels` | list | kinds of work handed to another model |

**The page may write only `defaultAgent`**: `PAGE_SETTINGS` in `crates/cutroom-server/src/import_guard.rs:29`; anything else is 403 "That engine setting
cannot be changed from the page." This is on purpose: other settings name programs the engine runs and files it opens. So this plan
widens that list by name and keeps the rule.

`imageGeneration` is set to `off` by our own server (`crates/cutroom-server/src/image_generation.rs`) and must stay out of the page.

### Requests at once: not an engine setting

It is `maxParallel` in the assistant host's own file, `agent.json` (`S apps/agent/src/config.ts:26`): default 4, at most 12
(`S apps/agent/src/host.ts:36`), read once when the host starts (`host.ts:673`). It counts per provider. Ollama and the local model always run
one at a time (`S apps/agent/src/providers.ts:321`). Scarlet changes it from its desktop shell only; there is no route.

We write that file: `compose::agent_json` in `crates/cutroom-engine/src/providers/compose.rs` puts in `providers`, `models` and `context` and keeps the
host's own fields. `Providers::update` (`providers/mod.rs:333`) saves, rewrites the file and asks for a host restart, which
`follow_providers` in `crates/cutroom-server/src/assistant.rs` does. **So the setting belongs in `PATCH /api/assistant`.**

**A restart stops what is running.** The host aborts its runs and hands them back as interrupted (`S host.ts:194`,
`S apps/server/src/routes/tasks.ts:534`), and the engine queues them again. Work goes on, but part of it is done twice.

### Suggested follow-ups: made and dropped

With `promptSuggestions` on, the engine asks the model for one more line and keeps it as `task.promptSuggestion`, at most 100 characters
(`S packages/shared/src/tasks.ts:123`, `:504`). Our chat never reads it, so its tokens are spent for nothing. Scarlet shows it as grey text in the
box, only for the newest request, when that is done and was not interrupted (`S apps/web/src/pages/simple/WorkspaceComposer.tsx:18`).

### Usage: counted, not shown

`GET /usage?by=project&report=1` (`S .../routes/tasks.ts:486`; client `usage('project', {report: true})` :825) gives totals, groups by project with
names, and breakdowns by assistant, model and day. `GET /projects/:id/usage?by=model` (`:481`; `projectUsage` :822) does one project.
`UsageTotals` (`S packages/shared/src/usage.ts:46`): `runs`, input, output, cache and reasoning tokens, `totalTokens`, and
`estimatedApiCostUsd`: what the tokens would cost at the provider's list price. It is `null` when any part has no known price, and
`unpricedModels` says which. It is not a bill: a subscription is paid another way, and a local model costs nothing per token.
Generation through Hearth, transcription and OpenProcessor are not in it. GETs pass the proxy as they are.

### In our page

`frontend/src/routes/settings/+page.svelte` has a section per topic, each loading on its own. `components/settings/ai/AiSection.svelte` holds the model cards;
`ai/engineDefault.ts` is the only writer of an engine setting. `components/chat/Composer.svelte` owns the message box; Tab is used only while the `/`
menu is open. `lib/chat/agentChoices.ts` has `isLocalAgent`.

## Design

### Section "How the assistant works" (after AI models)

Cards in `components/settings/assistant/`. Every control saves at once and goes back with the reason when refused, except the text box.

1. **Checking with you.** `Segmented` **Less / Balanced / More**. Below it one sentence from `CHECK_IN_KINDS[value]`
   (`S packages/shared/src/checkIn.ts:33`, exported): "Flags cuts that still sound wrong, details lost between takes and repeats that might be
   intentional. Flagged cuts are already made and wait under Needs review."
2. **How it writes to you.** A text box, 2000 characters with a count near the end, **Save**. Example as placeholder: "Keep notes short. Say times as
   1:05." Hint: "For editing habits, use a skill."
3. **Requests at once.** A select with 1, 2, 3, 4 (default), 6, 8, 10, 12. "For each provider. A local model always takes one at a time. More at once uses
   up a plan's limits sooner." When requests run now, changing it asks first: "The assistant restarts. Requests in progress stop and start
   again."
4. **Helper models.** Two selects, **Listens to sound** and **Watches video**, offered from `hearingModels(agents)` and `watchingModels(agents)`
   (`S packages/shared/src/capabilities.ts:390`, `:415`) over the online hosts' agents. Options: **Off**, **Automatic**, then each model, grouped **On your own
   hardware** / **Cloud**. Next to the select a chip, **Local** or **Cloud**, for the model that would be used now: `chooseListener` /
   `chooseWatcher` (:398, :428) say which. **Automatic** always names it: "Automatic (now Gemini, Cloud)".
   Choosing a cloud model says: "Sound from your footage is sent to Google" (or pictures), with the provider's name.
   A chosen model that is not signed in stays chosen and says that nothing listens for now. None on offer: "No model that can hear is set
   up", with a link up to AI models.
5. **Suggested follow-ups.** A switch. "After an answer, offers your next message."
6. **Learned rules.** A switch. "Reads what you ask for standing rules and offers them to you. Each read is a short model run. You approve every
   rule." Until the `skills-rules` plan ships there is nowhere to approve them; see J2.

### In the message box

When the newest request of the project's open mix is done, was not interrupted, waits for no transcript and has a `promptSuggestion`, and the box is
empty, a chip shows above it: **Suggested: "Trim the pauses in the intro"**, with an **x**. Pressing it, or Tab in the empty box, puts the words in the
box to be read and sent; it never sends by itself. Typing or **x** hides it until the next answer. While the `/` menu is open or a
question waits, there is none.

Tab in an *empty* box with a suggestion on screen fills it in; in every other case Tab moves the focus on as always, so a keyboard user is never
caught. The chip's button text says it: "Tab to use".

### Section "Usage" (before About)

- Three figures: tokens in all, runs, and **About $4.20 at list price**. Under them: "What these tokens would cost through the provider's API. Not a bill: a
  subscription is paid separately and a local model costs nothing per token. Pictures, video and speech made elsewhere are not counted."
- When some models have no price: "At least $4.20; no price is known for qwen3-32b." The engine gives `null` for the whole in that case, so add up the
  priced groups by model and say "at least".
- A `Segmented` **By project / By model / By day**, then a table: name, runs, input, output, cached, total, price. Largest first (days newest first), ten
  rows and **Show all**. A project in the Trash is marked. The table is the display; no chart (J4).
- In a project's chat, no counter. The numbers are looked up, not watched.
- It reads when it scrolls into view, with **Refresh**. Nothing is reset or deleted here.

### The two API changes

1. `PAGE_SETTINGS` becomes exactly `defaultAgent`, `checkIn`, `talkingToYou`, `promptSuggestions`, `learningChecks`, `listening`, `watching`.
   Values are checked by the engine's own schema (`ServerSettings`), which refuses anything else.
2. `PATCH /api/assistant` takes `max_parallel` (1 to 12; `null` goes back to the default) and `AssistantView` returns it. `AiConfig` keeps
   `max_parallel: Option<u8>` (`#[serde(default)]` is on the struct, so old files load); `agent_json` writes `maxParallel` when set and removes it
   otherwise.

### Reused, copied, new

Reused: `Segmented`, `ConfirmDialog`, `toast`, `Skeleton`, `ErrorState`, `isLocalAgent`, `agentLabel`, `formatBytes`' neighbour file for a token format. Imported from
`@scarlet/shared`: `CHECK_IN_KINDS`, `hearingModels`, `watchingModels`, `chooseListener`, `chooseWatcher`, `TALKING_TO_YOU_MAX`, types. Copied: nothing.
References for wording: `S apps/web/src/components/shell/{CheckInSettings,TalkingToYouSettings,RequestsAtOnce,ListeningSettings,UsageSettings}.tsx`. No outside API is
called by our code.

## Tasks

`frontend/src/**/*.test.ts` and Rust `#[test]` are tier `unit`, `frontend/e2e/**` is tier `e2e` (`scripts/guards/tiers.toml`); no new tier line. Watch each new test fail
first.

1. **Widen the guard.** `import_guard.rs`: the list, and its comment (it names `engineDefault.ts` as the only writer). In `proxy.rs`
   (`the_page_writes_only_the_settings_it_has_a_control_for`, :392) first add each new key as allowed (red), and as still refused: `imageGeneration`,
   `transcription`, `render`, `remoteVideoFolders`, `videoBrowsing`, `mediaStorage`, `taskModels`, and a body that mixes an allowed key with a refused one.
2. **`max_parallel` in Rust.** `config.rs` (`patched`: outside 1 to 12 is `Invalid` "Choose 1 to 12 requests at once."), `view.rs`, `mod.rs`, `compose.rs`.
   `AssistantPatch` has `deny_unknown_fields`; copy the `present` pattern of `default_model` for "null clears". Tests in `compose.rs`: written when set, removed when
   cleared, other host fields kept; in `config.rs`: 0, 13, null; an old `providers.json` without the field loads.
3. **Contract.** Run the crate test `the_committed_openapi_contract_is_current` (`app_tests.rs:603`): it rewrites both `openapi.json` files. Then
   `npm run gen:api` in `frontend/`. Commit all three together.
4. **Engine settings store.** New `lib/assistant/engineSettings.svelte.ts`: read once, `set(key, value)` shows the new value at once and puts the old one back when
   refused; a second change waits for the first. `engineDefault.ts` uses it. Test `engineSettings.svelte.test.ts`.
5. **Cards 1, 2, 5, 6** and the section. Tests per card: the value shown, a refused save goes back, the text box keeps an unsaved draft.
6. **Requests at once.** `RequestsAtOnceCard.svelte` through `aiApi.save({max_parallel})`. Whether something runs: `GET /under-way`
   (`S .../routes/tasks.ts:503`). The client has no method for it: add a small reader in `lib/assistant/`, as `lib/styles/api.ts` does for its route. Test: asks only when something runs; a saved 5 is offered though not in the usual list.
7. **Helper models.** `lib/assistant/helpers.ts` (`helperChoices(agents, medium)`, `usedNow(agents, setting)` with local or cloud and the provider's name),
   `HelperModelCard.svelte`. Tests: automatic names its model; a missing model stays chosen; a setting in the object form (`{model, effort}`) is read and kept
   when nothing is changed; local and cloud are told apart by `isLocalAgent` only.
8. **Suggestion in the chat.** `lib/chat/suggestion.ts` (`suggestionFor(tasks, dismissed)`), wired in `ChatPanel.svelte` and `Composer.svelte`. Tests:
   `suggestion.test.ts` (newest request only; none while one runs, after an interruption, for a retried one, or for another mix); `Composer.test.ts` (Tab
   fills an empty box; Tab with the `/` menu open still picks the skill; Tab with text moves on; it never sends).
9. **Usage.** `lib/usage/usage.ts` (`rows(report, by)`, `price(rows)` with exact, "at least" and none), `components/settings/UsageCard.svelte`. Tests: a `null` price with
   priced groups; a model with no name; no runs yet ("Nothing used yet"); day keys as the engine sends them, not shifted by the time zone.
10. **e2e** in `settings.spec.ts`: change checking, tone and the switches, reload, all are kept; put them back in `finally`, for the settings are shared by
    every test. Requests at once: change and reload. Usage: stand in for `**/engine/api/usage*` with `page.route`. In `queue`-like chat specs or a new
    `suggestion.spec.ts`: a stood-in finished task with a suggestion, press Tab, the words are in the box and nothing was sent. One pass at 430 px.
11. **Docs:** `docs-site/docs/configuration/app-settings.md` (both sections and the API paragraph: `max_parallel`), `ai-providers/overview.md` (helper models and what
    they are sent, under Privacy), `user-guide/editing-with-the-assistant.md` (suggested follow-ups, "What leaves your computer"),
    `user-guide/styles.md` (its warning mentions helper models: link to where they are set), `CHANGELOG.md`.

Lanes: 1 to 3 (Rust) first; then 4 to 7, 8, and 9 side by side.

## Security and privacy

- **The guard stays a list of names.** Never turn it into "everything but": a later engine version can add a setting that names a program or a file.
  `talkingToYou` goes into every prompt; it is the owner's own text, behind the sign-in, like a message.
- **Helper models can send sound and pictures of your footage to a provider.** The rule of this project is that only footage the owner picks goes to a cloud
  model. So the page always names the model that would be used, marks it Local or Cloud, and says what is sent before a cloud one is chosen.
  J1 decides what **Automatic** may choose.
- No keys are shown, moved or stored. `agent.json` holds keys: write it only through `files::write` (owner-only, whole or not at all), and never log it.
- A suggestion is model text: shown as text, put in the box as text, never sent by itself.
- Usage stays on the machine. Project names in it are untrusted text.
- Bounds: 2000 characters of tone, 1 to 12 requests, one settings save at a time, usage read on demand.

## Done when

- [ ] Each setting survives a reload and a restart of the app, and the engine and the host use it.
- [ ] The page still cannot write any other engine setting (tests prove it).
- [ ] With 2 at once, a third request to the same cloud provider waits; with a local model a second always waits.
- [ ] Nobody can turn on a cloud helper without reading what it is sent.
- [ ] After an answer a suggestion shows, Tab fills it in, and switched off it neither shows nor is asked for.
- [ ] Usage adds up: the rows sum to the total, and a missing price is said, not hidden.
- [ ] `cargo test`, `npm run check`, `npm test`, `npm run build`, the hooks and `scripts/e2e.sh` pass.
- **Needs a real model:** the same cut with **Less** and **More**; a tone ("answer in one sentence"); a suggestion; the usage of one request against the
  provider's own page.
- **Needs a real account:** a helper that hears, to see that it is used only when the main model cannot.

## Traps

- **T1. Saving `max_parallel` restarts the host.** `follow_providers` waits 200 ms, so a burst of saves is one restart. Do not write
  `agent.json` from anywhere else: `agent connect` rewrites it at start and keeps unknown fields.
- **T2. `Providers::update` does nothing when the config is unchanged.** Good: choosing the same number must not restart anything.
- **T3. `settings()` answers are shared for one moment** by the client (`client.ts:1322`). After a save use the answer of `updateSettings`.
- **T4. `watching: "auto"` is not one thing.** Which model it finds depends on who is signed in now. Work it out from the live host list and again on
  `host.updated`.
- **T5. The image has only Claude Code, and only if built or mounted with it;** the desktop app finds the owner's own programs. So the helper lists are
  often empty in the web app. The empty words must be right, not an empty select.
- **T6. `estimatedApiCostUsd` can be absent, `null` or 0**, which mean not worked out, unknown and free.
- **T7. Side runs count too:** rules, checks, helpers and style changes. By project they are in the project's sum; runs for the library itself have a project id with
  no name: call it "Styles and skills".
- **T8. Tab must not trap the focus.** Add the keyboard case to the test before writing the handler.
- **T9. The openapi test rewrites files and fails on purpose the first time.** Run it twice.
- **T10. `updateSettings` with `taskModels` needs a revision** (409 `task_models_changed`). Not sent in this plan; do not add it to the list "for later".

## Judgement calls for the owner

- **J1. Which helpers may "Automatic" choose for listening and watching?** Precondition for this page: before these two settings
  get controls, review them against the privacy rule in `CLAUDE.md` (only footage the owner picks goes to a cloud model) and
  have the owner decide. Recommendation: prefer a model on the owner's own computer, and use a cloud helper only when it was
  picked by name.
- **J2. Learned rules before there is a page for them.** Recommendation: ship this together with `skills-rules`. If this ships first, set the switch to off by
  default, since each read costs a model run and shows nothing.
- **J3. Work handed to other models** (`taskModels`, "motion graphics on a stronger model"). Recommendation: a later issue; it needs an editor for the list
  and its own privacy words.
- **J4. A chart of tokens by day.** Recommendation: no; the table answers the question.
- **J5. A spending limit.** The engine has none, and the price is an estimate. Recommendation: say in the docs to set one with the provider.
