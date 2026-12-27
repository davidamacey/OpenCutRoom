# Open WebUI

Open WebUI can ask OpenCutRoom what it is doing, make a project, copy files you picked from your photo library, and start an edit, a reel or a film export. It is not a second editor: edits are still reviewed, kept or rejected in OpenCutRoom.

OpenCutRoom serves this as an OpenAPI tool server under `/tools`. Open WebUI's page on these servers is [OpenAPI Tool Servers](https://docs.openwebui.com/features/tools/openapi-servers); the steps below follow it.

## Before you start

This is for the web (Docker) build. The desktop app listens only on its own computer, on a port it picks at each start, so a server cannot reach it.

- Open WebUI's **backend** makes the calls, so it must be able to reach OpenCutRoom. `localhost` there means Open WebUI's own container.
  - Same Docker network: add `docker-compose.openwebui.yml` to `COMPOSE_FILE` and set `CUTROOM_OPENWEBUI_NETWORK` to Open WebUI's network (or use `docker-compose.suite.yml` if Open WebUI is on the suite network). The address is then `http://opencutroom-app:5673/tools` (`<COMPOSE_PROJECT_NAME>-app` for an instance with another name). See [compose files](../configuration/compose-files.md).
  - Another machine: the address of the OpenCutRoom machine, with `CUTROOM_BIND_ADDR` set so it listens there. Use HTTPS for anything that leaves your own network, because the key travels in the request.
- Set `CUTROOM_PUBLIC_URL` to the address **you** open OpenCutRoom on in the browser (for example `https://cutroom.example`). Without it, links come back as paths only.

## 1. Make a key

Keys are made by the signed-in owner through `/api/tools/keys`. From a terminal on the OpenCutRoom machine (needs `curl` and `jq`):

```bash
read -rs -p 'OpenCutRoom password: ' PW; echo
jar=$(mktemp)
jq -n --arg p "$PW" '{password: $p}' \
    | curl -sS -c "$jar" -H 'content-type: application/json' -d @- http://127.0.0.1:5673/auth/login
curl -sS -b "$jar" -H 'content-type: application/json' \
    -d '{"name": "Open WebUI", "scope": "read+run"}' http://127.0.0.1:5673/api/tools/keys
rm -f "$jar"; unset PW
```

The answer holds the key (`cutk_...`). It is shown this once: only a hash of it is stored.

| Scope | May |
| --- | --- |
| `read` | list projects, see status and exports, get links |
| `read+run` | the same, and make projects, search the photo library, copy items from it, and start edits, reels and film exports |

`GET /api/tools/keys` lists keys (name, scope, last four characters, last use). `DELETE /api/tools/keys/{id}` revokes one; it stops working at once. At most 50 keys exist.

## 2. Add the tool server

In Open WebUI, as an admin:

1. **Settings > Integrations** (admin section). Under **Tools**, click **+** next to **Connectors** and choose **OpenAPI**.
2. **URL**: `http://opencutroom-app:5673/tools` (or your address, ending in `/tools`). Leave **OpenAPI Spec** at its default, `openapi.json`.
3. **Auth**: **Bearer**, and paste the key.
4. **Verify Connection**, then **Save**.
5. **Access**: limit the server to yourself. A Bearer key is shared by everyone who may use the server, so whoever can use it sees your projects.

Then switch it on in a chat under **+ > Tools**, or add it to a model's **Tools** in **Workspace > Models**.

For a look-only setup, either use a `read` key, or put only these names in the **Function Name Filter List**: `cutroom_list_projects`, `cutroom_project_status`, `cutroom_recent_exports`, `cutroom_open_link`.

## The tools

After **Verify Connection**, these ten appear (`(run)` needs a `read+run` key):

| Tool | Takes | Answers |
| --- | --- | --- |
| `cutroom_list_projects` | `search`, `limit` (1 to 50), `cursor` (all optional) | name, length, file count, edits waiting for review, what it is busy with |
| `cutroom_project_status` | `project_id` | file counts and up to 10 names, up to 5 waiting edits, up to 10 assistant requests (with a waiting question) and jobs with progress, a link |
| `cutroom_recent_exports` | `project_id`, `limit` (1 to 25) (optional) | export jobs: state, progress, file name, why one failed |
| `cutroom_start_edit` (run) | `project_id`, `instruction` (up to 4000 characters), `skill` (optional) | the request's id and state; the same request twice starts once |
| `cutroom_export_film` (run) | `project_id`, `quality`: `compressed`, `high` (default) or `original` | the export job; one film per project at a time |
| `cutroom_open_link` | `project_id` | the editor and export page addresses |
| `cutroom_create_project` (run) | `name`, `request_id` | the new project's id and link |
| `cutroom_find_library` (run) | `search` words and/or `from`, `to` days; `library`, `limit` (1 to 20) (optional) | the library's name, and each item's id, file name and date |
| `cutroom_pull_items` (run) | `project_id`, `ids` (1 to 20), `library` (optional), `request_id` | the copy job |
| `cutroom_start_reel` (run) | `project_id`, `instruction`, `request_id` | the request's id |

Things to ask: "What is OpenCutRoom working on?", "Make a vertical short from the lake project", "Is my export done?", "Make a reel of our July days at the lake".

### From a sentence to a reel

1. `cutroom_find_library` with what you are after. The chat shows you the list of names and dates.
2. You say which ones, or yes to all. The model is told to wait for that; nothing is copied before.
3. `cutroom_create_project`, then `cutroom_pull_items`. Copying takes a while; `cutroom_project_status` shows it.
4. `cutroom_start_reel` once the files are in (it refuses while they are still being copied). The assistant uses the `prompt-reel` skill, and its edits wait for you in OpenCutRoom.

The photo library must be set up under Settings > Suite ([suite](suite.md)). The yes is asked for by the tools' descriptions; OpenCutRoom cannot check that the chat model asked you.

A `request_id` is any new id of 8 to 64 letters, digits or dashes. A call repeated with the same one, by a retry or a model trying again, answers as before and starts nothing. The same id with other values is refused. Ids are remembered for 7 days, per key.

Notes:

- An edit runs on the model the project uses. If it has none, OpenCutRoom picks by its own rule (the local model when one is set) or refuses.
- A skill is named as in OpenCutRoom's `/` menu. A wrong name answers with the list of skills.
- A question the assistant asks is shown, and answered in OpenCutRoom.
- An exported film goes to the films folder. It is not sent to the photo library from here.

## Privacy

What the Open WebUI chat model receives, and so what leaves your machine if that model is a cloud one:

- project names, file names, lengths and counts;
- short excerpts (at most 140 characters) of edit descriptions, requests and questions. These can quote words said in your footage;
- job states and finished file names;
- from a library search, up to 20 file names with their capture dates. No places, people, captions or transcripts.

It never receives video, sound or pictures, full transcripts, file paths, or coordinates. Absolute paths, keys and long decimal numbers are replaced in the excerpts.

What it sends: the words of an edit request go to the assistant model of that project. A chat model can be talked into calling a tool by text it has read (a web page, a document). Keep a `read` key where that matters; with `read+run`, the worst it can do is read names and dates from your photo library, make projects, copy library originals into them, and queue edit proposals and film exports, which you can reject or delete. Nothing is deleted or published by these tools.

## Limits and errors

Each key may make 30 looking calls at once (then one per second; a library search counts as looking) and 5 starting calls (then one per minute; a repeated call counts too). A project holds at most 10 unfinished requests before the tools refuse another. Errors come back as one sentence in `{"error": {"code", "message"}}`.

| You see | Do |
| --- | --- |
| "needs a valid OpenCutRoom tool key" | check the key and that Auth is Bearer |
| "This key can only look" | make a `read+run` key |
| "The video engine is not ready" | wait a moment, or check OpenCutRoom's `/healthz` |
| No tools after Verify | the URL must end in `/tools`, and be reachable from Open WebUI's backend |
| Links start with `/p/` | set `CUTROOM_PUBLIC_URL` |
