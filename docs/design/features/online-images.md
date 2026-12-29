# Make pictures with an online model as well as your own server

Size: L\
Depends on: nothing

## Summary

You will be able to choose where a picture is made: on your own server through Hearth, as now, or by an online model
with your own API key (OpenRouter, OpenAI, or any address that speaks the same API). The choice works on the Generate
page and in the chat, and the assistant still has one tool for making a picture.
Today pictures come from Hearth only, so without a GPU server at home there is no way to make one. Online models show
an "Online" label, cost money on your account, and are never used without you choosing them.

Checked on 2026-12-29 against `main` after 0.4.0. Paths marked S are in Scarlet's source (`engine/.scarlet/`, made by
`engine/prepare.sh`); all others are ours. Line numbers move: search for the name when one is off.

## What exists today

### Ours

- **One provider.** `crates/cutroom-gen/src/provider.rs:231` is the trait `GenerationProvider`; the only
  implementation is `HearthProvider` (`crates/cutroom-gen/src/hearth/mod.rs:299` on).
  `crates/cutroom-server/src/wire/generation.rs:108` builds it from `hearth_url` and `hearth_key` for every request.
- **Catalogue.** `GenModel` (`provider.rs:53`) and `Catalog::choose` (`provider.rs:100`): with no model named, the
  *first available* model that has the capability is used. Its error sentences name Hearth (`provider.rs:112-131`).
- **A picture.** `make_picture` (`hearth/mod.rs:190`) posts the OpenAI image request with `response_format: b64_json`,
  waits up to 25 minutes, takes at most 64 MiB and checks the PNG, JPEG or WebP signature (`sniff`, `hearth/mod.rs:287`).
- **Bounded HTTP helpers.** `hearth/http.rs`: `transport`, `checked`, `one_line`, `bounded`, `save`. They are
  `pub(super)` and their sentences say "Hearth".
- **Jobs.** `crates/cutroom-gen/src/jobs.rs:297` `run`; a picture is made in `make`, written to
  `<data>/generated/<project>/`, imported into the project, and recorded as a take or a gap change. `PROVIDER = "hearth"`
  (`jobs.rs:38`) is written on every take (`jobs.rs:586`, `sound.rs:468`). Kinds: `gen_image`, `gen_video`,
  `gen_sound`, `library_sound` (`jobs.rs:32-36`), each with one job at a time and two hours
  (`wire/generation.rs:20-25`).
- **A stopped server fails its jobs and does not start them again** (`crates/cutroom-core/src/jobs.rs:235-246`). Good:
  a paid picture is never bought twice by a restart.
- **Routes.** `GET /api/gen/models` and `POST /api/projects/{pid}/gen/image` (`crates/cutroom-gen/src/routes.rs:76-77`).
- **Settings.** `hearth_url`, `hearth_key` in `crates/cutroom-core/src/settings.rs:28-31`; `KEYED_ADDRESSES`
  (`settings.rs:257`) removes a saved key when its address changes; `SECRET_VARS` (`config.rs:201`) names the secrets
  that also have a `_FILE` form; `connection()` (about `settings.rs:352`) gives the address and key a test uses.
- **Page.** `frontend/src/lib/components/gen/GenerateForm.svelte` (model, licence, size), `lib/gen/form.ts:18`
  `pickModel` (the first usable model), `components/settings/SuiteCard.svelte`, `settings/ai/ProviderCard.svelte`
  (the Local and Cloud chip), `routes/settings/+page.svelte:56-83`.
- **Assistant.** `cutroom-mcp/src/tools.ts:204` `generate_image` and `list_creative_models`: thin calls to the routes
  above. The text says "It runs on a shared GPU".

### Scarlet's own mechanism, and that it is off

- S `apps/agent/src/runners/image.ts` makes pictures through OpenRouter or an OpenAI-style address. It runs only as a
  helper of an assistant request: the tool `image_generate` exists only when the task has files and an
  `imageGenerator` (S `packages/mcp/src/graphics-tools.ts:866`). The picture lands in the task's folder, not in the
  media bin.
- cutroom sets the engine's `imageGeneration` to `off` whenever the engine is ready or settings change
  (`crates/cutroom-server/src/image_generation.rs:11`, called from `background.rs:32`), and the page cannot turn it
  back on: `PAGE_SETTINGS` allows only `defaultAgent` (`import_guard.rs:29`).

## Design

### Decision: an online provider in `cutroom-gen`; Scarlet's stays off

| | Online provider in `cutroom-gen` | Turn on Scarlet's |
| --- | --- | --- |
| Generate page | the same form, queue, cancel, takes and gap fill | impossible without a new path: it needs a running assistant task |
| Chat | the same `generate_image` tool with more models | a second tool beside ours, so the assistant has two ways to do one thing |
| Where it lands | the media bin, with provenance and a take record | the task's folder; the assistant must import it |
| Key | its own setting, tested on its own | the chat provider's connection |
| Sends project frames | no (words only, see Security) | it may, for edits |
| Code | about one small Rust module and a settings card | a patch or two and new page work |

Rejected: turning on Scarlet's. It fails the owner's two conditions (the Generate page, and exactly one way).
`image_generation.rs` and its tests stay as they are; update its first comment line, which says "pictures come from
Hearth only".

### What the provider's API is (read on 2026-12-29)

- **OpenRouter**, [Image generation](https://openrouter.ai/docs/guides/overview/multimodal/image-generation):
  `POST /api/v1/images` with `model`, `prompt`, `n`, `aspect_ratio`, `resolution`; without `response_format` the
  answer holds `data[].b64_json`. `GET /api/v1/images/models` lists models with `supported_parameters` (typed: `enum`,
  `range`, `boolean`; a missing key means not supported). It answered without a key when tried, with 68 models: 66 state
  `aspect_ratio`, 32 `resolution`, only 6 `size`. So send a shape, not pixels. Models served only by the Images API do
  not work through `/chat/completions`, which is the route Scarlet's runner uses: do not copy it.
- **OpenRouter errors**, [Errors](https://openrouter.ai/docs/api/reference/errors-and-debugging): 402 no credit, 403
  key limit or moderation, 429 rate limit, 502/503 model down. An error can also come **inside a 200**, so look for
  `error` in every body.
- **OpenAI**, [Images](https://developers.openai.com/api/reference/resources/images): `POST /v1/images/generations`.
  GPT image models always answer base64 and **do not support `response_format`**. The current ones take
  `WIDTHxHEIGHT` with sides a multiple of 16, at most 3840, between 655,360 and 8,294,400 pixels.
- **Other addresses** (a LAN server, a gateway): the OpenAI request. Many answer a URL unless asked for
  `response_format: "b64_json"`, so it is sent to them.

### Two request shapes, chosen by the address

| Address host | Path under the base | Size | `response_format` | Model list for the settings card |
| --- | --- | --- | --- | --- |
| `openrouter.ai` | `/images` | `aspect_ratio`, and `resolution` when listed | not sent | `GET /images/models` |
| `api.openai.com` | `/images/generations` | `size` | not sent | none: type the id |
| anything else | `/images/generations` | `size` | `b64_json` | none: type the id |

`n` is always 1. Nothing else is sent: no `user`, no `HTTP-Referer`, no title header (those are optional and would name
the app or the person).

### Sizes

Online models offer: `1536x864`, `864x1536`, `1024x1024`, `2048x1152`, `1152x2048`. All satisfy OpenAI's rule. For
OpenRouter, `aspect_ratio` is the reduced ratio (`16:9`, `9:16`, `1:1`) and, when the model lists `resolution`, `1K` for a
long side up to 1536 and `2K` above. Offer only the shapes the saved model's list has.

### Which model runs when none is named

1. Hearth is set up: a home model, as now. If Hearth is down or has no picture model, the job **fails with that reason**;
   it never moves to a paid model by itself.
2. Hearth is not set up and an online model is: the first online model in the settings' order.

The server writes the chosen model into the job's request before queueing, so the stored job says what ran.

### Settings

| Setting | Env | Meaning |
| --- | --- | --- |
| `online_image_url` | `CUTROOM_ONLINE_IMAGE_URL` | base address, such as `https://openrouter.ai/api/v1` |
| `online_image_key` | `CUTROOM_ONLINE_IMAGE_KEY` (and `_FILE`) | the key |
| `online_image_models` | none | up to 8 chosen models: `{ id, name, ratios?, resolutions? }` |

Keeping the chosen models in the settings means the Generate page needs no call to the provider, and works when the
provider is slow. The key and address go into `KEYED_ADDRESSES`, so a key never follows a changed address.

### What the user sees

**Settings**, a new card "Online pictures" after Suite connections:

- **Address**: a select with OpenRouter, OpenAI and Other; Other shows a text field.
- **Key**: as in `SuiteCard` (typed once, never shown again, Remove).
- **Test**: asks the provider about the key without making a picture, and shows the sentence. OpenRouter:
  `GET /key`, which `crates/cutroom-engine/src/providers/check.rs` already does for the chat provider. Others:
  `GET /models`. A provider that answers 404 there is shown as "reached; the key can't be tested without making a
  picture".
- **Models**: for OpenRouter a searchable list from the provider with tick boxes; for the others a text field and
  **Add**. Order matters: the first is the default. At most 8.
- One line: "Your words are sent to this service, and each picture is charged to your account there. Set a spending
  limit on the key." with a link to the provider's terms.

**Generate page**, tab Picture:

- The model select groups models under "On your server" and "Online" (`<optgroup>`).
- With an online model chosen: a chip **Online**, and the note "Sent to openrouter.ai and charged to your account."
  (the host from the server's answer) in place of the licence line "not stated by its server".
- With only an online service set up, tabs Video and Sound stay, and say "Video needs Hearth" with a link to
  Settings, instead of the whole form being "not set up".

**Chat**: `list_creative_models` gains `source: "home" | "online"`. `generate_image` says: "Some models run online and
cost the editor money: use one only when the editor asked for it or it is the only kind there is." No second tool.

### Data flow

```text
GenerateForm / generate_image
  -> POST /api/projects/{pid}/gen/image { prompt, size, model? }
  -> submit(): fill in the default model, choose the lane (gen_image or gen_image_online)
  -> jobs::run -> Router provider
       id starts "online:" -> OnlineImages::image -> provider's API
       else                -> HearthProvider::image
  -> <data>/generated/<project>/<uuid>.png -> engine import -> take or gap change
```

- `Router` (new) implements `GenerationProvider`: it holds `Option<HearthProvider>` and `Option<OnlineImages>`, merges
  the catalogues and sends video, sound, library and rewrite calls to Hearth.
- Online ids are `online:<provider's id>` everywhere outside `online/`, so an id cannot clash with Hearth's.
- `gen_image_online` is a new job kind with concurrency 2 and a 10 minute limit, so an online picture does not wait
  behind a 25 minute home one. The page's queue already shows every kind that starts with `gen_`
  (`frontend/src/lib/gen/jobs.ts:9-13`).

## Tasks

Standards for every task: `cargo fmt`, `clippy -D warnings`, no `unwrap` outside tests, `thiserror` errors, a timeout
and a size limit on every call; `npm run check`; hooks on the touched files. A test is written first and seen to fail.

### 1. Take the Hearth name out of the shared HTTP helpers

- Move `crates/cutroom-gen/src/hearth/http.rs` to `crates/cutroom-gen/src/http.rs`, `pub(crate)`, each function that
  writes a sentence taking `who: &str`. Hearth passes "Hearth".
- `error.rs`: `Unauthorized` and `Busy` carry the service's name. Add `NoCredit(String)` (402; status 402 is kept out
  of our own API: answer 409, code `no_credit`).
- `NotConfigured` becomes "Generation is not set up: add Hearth or an online picture service in Settings."
- Move `sniff` beside them. `provider.rs:112-131`: the sentences use the model's own name.
- Test (unit): the existing `hearth/tests.rs` sentences stay the same; a new test asks for a 402 sentence with another
  name and fails before the change.

### 2. Settings

- `settings.rs`: the three fields in `Settings`, `SettingsView` (`online_image_key_set`), `SettingsPatch`; `into_changes`
  checks the address with `check_url`, at most 8 models, ids 1 to 200 characters without white space or control
  characters. Add the pair to `KEYED_ADDRESSES` and change its length. `config.rs`: `SeedSettings`, `SECRET_VARS`.
- `docker-compose.yml`, `.env.example`, `scripts/e2e.sh` (write the two variables empty, as line 93 does for Hearth).
- Tests (unit): a changed address drops the key; `_FILE` works; a ninth model is refused; the view never holds the key.
  Extend the table in `settings.rs:610`.

### 3. `crates/cutroom-gen/src/online/mod.rs`

- `OnlineConfig { base, key: Secret, models }` with a `Debug` that hides the key, `OnlineImages::new`, `catalog()`
  (from the config, no network), `image()`.
- Client from `cutroom_core::net::Clients` rules: 5 s to connect, 5 minutes for a picture, **no redirects**.
- Reads at most 90 MiB of JSON, takes `data[0].b64_json`, at most 64 MiB decoded, checks the signature with `sniff`.
  Also takes a `data:image/...;base64,` URL. An `http` URL in the answer is refused: "The service answered with a link
  instead of a picture." Never fetched.
- A body with `error` is an error whatever the status. The provider's sentence goes through `one_line`.
- **No second try** after a timeout or a broken answer: the picture may have been charged. The sentence says so:
  "It took too long. The service may still have charged for it."
- Tests (unit, fake server from `testing.rs`): the three request bodies above, exactly; an error inside a 200; 401, 402,
  403, 429; a link; bytes that are no picture; a body over the limit; a redirect is not followed; the key is not in any
  error, log line or `Debug`.

### 4. `crates/cutroom-gen/src/router.rs`

- Merge and route as in Design. If Hearth's catalogue fails and online models exist, `GET /api/gen/models` answers
  `available: true` with the online models and `reason` holding Hearth's sentence; the page shows it above the select.
- `GenModel` gains `source: Source` (`home`, `online`) and `host: Option<String>`.
- `jobs.rs`: replace `PROVIDER` with the chosen model's provider word: `hearth`, `openrouter`, `openai` or `online`.
  Old takes stay `hearth`.
- `submit` (`routes.rs:139`): for a picture, fill in the default model, and pick the kind. `KINDS` becomes five long;
  `register` gives the new lane its own numbers.
- `wire/generation.rs:108`: build the router; `None` only when neither is set up.
- Tests (unit): Hearth down and no model named, with an online model set up: the job fails and the fake online server
  **saw no request**; only online set up: its first model is used and stored in the job; a video with an online id is
  refused; both catalogues are merged.

### 5. The check and the list for the card

- `POST /api/settings/check` takes a `service`; add `online_images` to `SuiteService`. **Do not** add it to
  `suite_check::SERVICES` or to `api/status.rs:86-91`: those run by themselves, and an online service must not be
  contacted unless someone presses Test.
- `GET /api/gen/online-models?q=&limit=&cursor=`: the provider's list, only for `openrouter.ai`, 10 s, at most 4 MiB,
  kept for 10 minutes. 409 for other addresses. It takes no address from the request.
- Tests (unit): a fake list of 300 models is paged; a list of another shape gives a sentence, not a panic; the status
  route makes no online call.
- Contract: run `cargo test -p cutroom-server the_committed_openapi_contract_is_current` twice (it writes, then
  passes), then `npm run gen:api` in `frontend/`.

### 6. Settings card

- `components/settings/OnlineImagesCard.svelte`, using `typedTest.svelte.ts`, `ServiceReport.svelte`, `losesKey` and
  `urlError` from `forms.ts`. Its helpers go in `components/settings/onlineImages.ts`.
- Tests (unit, Vitest): changing the address with a saved key says it must be typed again; the ninth tick is refused;
  the first model is marked as the default.

### 7. Generate page and queue

- `GenerateForm.svelte`, `lib/gen/form.ts` (`pickModel` prefers home models; a function that groups them),
  `components/gen/OnlineNote.svelte`. `QueueList.svelte:23` needs no change: the default word is "A picture".
- Tests (unit): with a home and an online model, the home one is chosen; with only online models, the note shows.

### 8. The assistant's tools

- `cutroom-mcp/src/tools.ts:204`: the description, and `source` in `list_creative_models`. `server.ts:88` still passes
  `assignment.imageGenerator` on; leave it out and say why in a comment, so `image_generate` cannot appear even if the
  engine setting is missed once.
- Tests (unit): the tool list never holds `image_generate`, given an assignment that names a generator.

### 9. Browser test (e2e)

- `frontend/e2e/support/onlineImages.ts`: a fake provider made like `withHearth` in `support/hearth.ts`, answering a
  small real PNG. `frontend/e2e/online-images.spec.ts`: set the address and key in Settings, test, add a model by
  hand, generate, see it in Generated files; then change the address and see the key gone. At desktop size and 430 px.

### 10. Docs

- `docs-site/docs/user-guide/generating.md` ("Pictures come from Hearth only" goes), `configuration/app-settings.md`,
  `configuration/environment-variables.md`, `installation/security.md` (what leaves the machine), `about.md`, `faq.md`,
  `ai-providers/overview.md`, `api-reference/routes.md`. In `CLAUDE.md`: "Generation models are read from Hearth, never
  hard-coded" becomes "from the provider or the settings". `docs/design/00_plan.md:233`: add the online provider.

## Security and privacy

- **What leaves the machine:** the prompt, the model id, the size and the key, to the address the owner typed. Never a
  frame, transcript, place, person or project name. With **Let ... write a fuller prompt**, Hearth's chat model
  rewrites the words first, and for a gap it sees the names of the neighbouring clips; the rewritten words then go
  online. Tell that model not to repeat file names, and say on the page that the fuller prompt is what is sent.
- **Key:** in the settings store like the others, write-only through the API, never in a log, an error or a job.
- **Untrusted input:** model names and errors are quoted on one line without control characters; a picture is checked
  by its signature and then probed by the engine. SVG and GIF are refused.
- **Bounds:** listed in tasks 3 and 5. The server calls only the saved address; the browser calls none.
- **An `http://` address** outside the home network sends the key in the clear: the card warns, see J4.
- A picture made from instructions hidden in a transcript costs money. The tool text asks for the editor's wish, the
  key has a limit at the provider, and J2 adds a switch.

## Done when

1. With only an OpenRouter key saved, a picture made on the Generate page appears in the media bin; its take, if made
   for a clip, says `openrouter`.
2. "Make a picture of a red bicycle" in the chat makes one through `generate_image`, and the tool list holds no other
   picture tool.
3. With Hearth set up but stopped and no model chosen, the job fails naming Hearth and nothing is charged.
4. Changing the address removes the saved key; the log of a whole run holds no part of the key.
5. An online picture starts while a home one is running.
6. Both hook stages and `scripts/e2e.sh` pass on the merged tree.

**Needs a person:** one real picture from OpenRouter and one from OpenAI, with the owner's keys (a few cents), and a look
at whether the shape is right. The fake server cannot show that a model honours `aspect_ratio`.

## Traps

- **Green on the fake, broken for real:** OpenAI refuses `response_format` for its current models. A shared request body
  for "everything OpenAI-like" fails only against the real one.
- `Catalog::choose` with no id takes the first *available* model. Merging the catalogues without the rule above
  sends words online as soon as Hearth is down.
- Adding the service to `SERVICES` contacts the provider every time the page asks for the status.
- `KEYED_ADDRESSES` and `SECRET_VARS` have their length in the type: the compiler tells you, but the table test in
  `settings.rs` must be extended by hand.
- A picture's real size differs from the one asked for. Use the engine's probe, never the request, for its size.
- Hearth's sentences are matched by tests and docs. Task 1 must not change one.

## Judgement calls for the owner

- **J1. Reuse the chat's OpenRouter key?** Recommended: no, a key of its own. A separate key can have its own spending
  limit, and turning pictures on stays a decision. The card can say "you have an OpenRouter key for the chat; make
  another for pictures".
- **J2. May the assistant use online pictures?** Recommended: yes when the editor asked for a picture, with a tick on
  the card "The assistant may use these", on by default. Off hides online models from `list_creative_models`.
- **J3. Show prices?** Recommended: not now. OpenRouter gives them per provider and per unit, so a wrong figure is likely.
  Link to the model's page.
- **J4. Allow `http://` addresses?** Recommended: yes, for home servers, with a warning unless the host is a private
  address or a name without a dot.
- **J5. Editing a picture online (sending one in)?** Recommended: a later step. It is the first time project pictures
  would leave the machine and needs its own consent on the page.
