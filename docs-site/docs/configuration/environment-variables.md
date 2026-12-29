# Environment variables

The web app reads these from `.env`. Start from `.env.example`. Where the **Settings** page offers a value too (addresses, keys, the local model, the films folder), the variable is only the first value: what you save there wins. `ANTHROPIC_API_KEY` is used whenever no Anthropic key is saved.

## Secrets from files

`CUTROOM_PASSWORD` and every key also has a `_FILE` form, for example `CUTROOM_HEARTH_KEY_FILE`. It is the path, **inside the container**, of a small file that holds the value: a file in the data folder (`/data/...`), or a Docker secret you add in a compose file of your own. A file that is set wins over the plain variable. Set a `_FILE` variable only when the file exists: the app does not start if it cannot read it.

## Required

| Variable | What it is |
| --- | --- |
| `CUTROOM_PASSWORD` or `CUTROOM_PASSWORD_FILE` | sign-in password, at least 12 characters |
| `CUTROOM_DATA_DIR` | writable data folder on the host, owned or writable by user 1000 |
| `CUTROOM_MEDIA_DIR` | footage folder on the host, mounted read-only |

## Common

| Variable | Default | What it is |
| --- | --- | --- |
| `COMPOSE_FILE` | `docker-compose.yml` | the compose files to use, separated by `:`; see [compose files](compose-files.md) |
| `CUTROOM_BIND_ADDR` | `127.0.0.1` | host address the app listens on |
| `CUTROOM_PORT` | `5673` | host port the app is reached on; inside the container it is always 5673 ([a second instance](../operations/second-instance.md)) |
| `CUTROOM_PUBLIC_URL` | none | the address you open the app on, for full links from the Open WebUI tools |
| `CUTROOM_HTTPS_NAMES` | none | names and addresses you open the app on, separated by commas: it then answers HTTPS as well, with a certificate it makes ([HTTPS](../installation/security.md#https-on-the-home-network)) |
| `CUTROOM_HTTPS_CERT_FILE`, `CUTROOM_HTTPS_KEY_FILE` | none | your own certificate (with its chain) and key instead, PEM files, as paths inside the container |
| `CUTROOM_GPUS` | `all` | NVIDIA GPUs `docker-compose.gpu.yml` gives the app: `all`, or host numbers such as `0` or `0,2` |
| `CUTROOM_LOCAL_MODEL_URL` | none | a model server with an Anthropic-style API |
| `CUTROOM_LOCAL_MODEL_INPUTS` | `text` | what that model takes: `text`, and `image` or `audio` after a comma |

## Suite services

All optional. They reach the app with any compose files; `./setup-opencutroom.sh` writes them (see [suite integrations](../integrations/suite.md)). Each `KEY` below also has its `_FILE` form.

| Variable | What it is |
| --- | --- |
| `CUTROOM_OPENPROCESSOR_URL`, `CUTROOM_OPENPROCESSOR_KEY` | the library, with a person's key |
| `CUTROOM_OPENPROCESSOR_KEY_FILE` | the key from a file |
| `CUTROOM_OPENPROCESSOR_WRITE_KEY` | a second key, only for what a button press writes to the library (`curation.read`, `library.write`, `curation.write`) |
| `CUTROOM_OPENPROCESSOR_WRITE_KEY_FILE` | the write key from a file |
| `CUTROOM_OPENPROCESSOR_NETWORK` | the Docker network `docker-compose.openprocessor.yml` joins |
| `CUTROOM_OP_PROJECT` | the library (its slug) finished films are added to |
| `CUTROOM_OP_FILMS_DIR` | the films folder as OpenProcessor sees it; unset, films are left for the library's own scan and no footage can be sent to the library. Footage sent from a project is copied to `sent/` in the films folder, and the library reads it from there, so keep it |
| `CUTROOM_HEARTH_URL`, `CUTROOM_HEARTH_KEY` | generation |
| `CUTROOM_HEARTH_KEY_FILE` | the key from a file |
| `CUTROOM_TRANSCRIBE_URL`, `CUTROOM_TRANSCRIBE_KEY` | transcription, with the engine's internal secret |
| `CUTROOM_TRANSCRIBE_KEY_FILE` | the secret from a file |
| `CUTROOM_TRANSCRIBE_CLIENT` | this app's name as a client of a shared engine; it then uses that client's secret, not the key |
| `CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE` | the path in the container of the client's secret: 32 or more characters, mode 600 |
| `CUTROOM_TRANSCRIBE_BACKEND_URL`, `CUTROOM_TRANSCRIBE_BACKEND_TOKEN` | [editing cues](../user-guide/editing-cues.md): OpenTranscribe's backend, with a service token that has `media:read` |
| `CUTROOM_TRANSCRIBE_BACKEND_TOKEN_FILE` | the token from a file |
| `CUTROOM_OPENSPEAKERS_URL`, `CUTROOM_OPENSPEAKERS_KEY` | voices and narration |
| `CUTROOM_OPENSPEAKERS_KEY_FILE` | the key from a file |
| `CUTROOM_OPENSPEAKERS_NETWORK` | the Docker network `docker-compose.openspeakers.yml` joins |
| `CUTROOM_MASKS_URL` | the service that finds and follows a subject in a clip (AI masks); you run it, none ships with OpenCutRoom, and it has no key |

## Sound clean-up and separation

The audio engine reads the sound from a folder that it and OpenCutRoom both mount. Add `docker-compose.audio.yml` to `COMPOSE_FILE` and set the first two; setup does both. The transcription address and secret above are used to reach the engine.

| Variable | Default | What it is |
| --- | --- | --- |
| `CUTROOM_AUDIO_SHARE_HOST_DIR` | none, required by the file | the shared folder on the host, writable by user 1000 |
| `CUTROOM_AUDIO_ENGINE_SHARE_DIR` | none, required by the file | the same folder as the audio engine sees it, under its scratch root |
| `CUTROOM_AUDIO_SHARE_DIR` | `/audio-share` | where the folder is mounted inside OpenCutRoom |
| `CUTROOM_AUDIO_GRPC_URL` | the transcription host, port 8711 | the engine's gRPC address |
| `CUTROOM_ENGINE_NETWORK` | `ot-engine-shared` | the shared engine's Docker network (`docker-compose.engine-shared.yml`) |

For our own engine (`docker-compose.engine.yml`):

| Variable | Default | What it is |
| --- | --- | --- |
| `ENGINE_IMAGE` | none, required by the file | the engine image on this computer; it is never pulled |
| `CUTROOM_ENGINE_MODELS_DIR` | none, required by the file | its models on the host, outside the data folder |
| `CUTROOM_ENGINE_DOWNLOADED_DIR` | none | models already on the host, as a Hugging Face cache: `engine-models` copies from there before it downloads; only read |
| `CUTROOM_ENGINE_PROFILE` | `cpu`; `auto` with the GPU file | the engine's GPU profile |
| `CUTROOM_ENGINE_GPU` | none, required by `docker-compose.engine-gpu.yml` | the number of the one card it may use |
| `OT_ENGINE__GPU__VRAM_BUDGET_MB` | none: what is free | the most memory of that card the engine may use, in MiB |
| `HF_TOKEN` | none | a Hugging Face token, only for a model that needs one; given to the `engine-models` job |

Setup also reads these from its environment, to run without questions. It never writes them to `.env`.

| Variable | What it is |
| --- | --- |
| `SETUP_OPENPROCESSOR_KEY` | the library's read key, stored as a secret file |
| `SETUP_OPENPROCESSOR_WRITE_KEY` | the write key, stored as a secret file |
| `SETUP_OPENSPEAKERS_KEY` | the key of a proxy in front of OpenSpeakers, stored as a secret file |
| `SETUP_ENGINE_SECRET_FILE` | a shared engine's client secret, as a file |
| `SETUP_ENGINE_GPU` | the card for our own engine |

## Behind a web proxy

If the internet is only reachable through a proxy, give the container the standard variables. `.env` does not pass them on: set them in [Docker's own proxy settings](https://docs.docker.com/engine/cli/proxy/), which every container gets, or under `environment:` in a compose file of your own. The desktop app takes them from its environment.

| Variable | What it is |
| --- | --- |
| `HTTP_PROXY`, `HTTPS_PROXY` | the proxy for `http://` and for `https://` addresses |
| `ALL_PROXY` | the proxy for both, where the one above is not set |
| `NO_PROXY` | addresses to reach directly, separated by commas |

OpenCutRoom uses them for the suite services and the model providers. An address at home never goes through the proxy, whatever these say, so its key is not shown to it: this computer, a private IP address, a name without a dot (such as a Docker service) and names ending in `.local`, `.lan`, `.internal`, `.home.arpa`, `.localhost` or `.ts.net`. Add any other name of a server at home to `NO_PROXY`. A proxy can read a key sent to an `http://` address, so use `https://` on the internet.

Sound clean-up and separation always connect directly. Claude Code reads the same variables itself, so put `localhost,127.0.0.1` in `NO_PROXY` if you use a local model.

## Behind the home gate

Off by default. These apply when `docker-compose.gate.yml` is in `COMPOSE_FILE`; see [behind the home gate](../installation/security.md#behind-the-home-gate).

| Variable | What it is |
| --- | --- |
| `CUTROOM_GATE_SECRET_HOST_FILE` | the file on the host that holds the gate's secret for this app: 32 or more printable ASCII characters without spaces, mode 600, owned by user 1000 |
| `CUTROOM_PUBLIC_URL` | required here: `https://cutroom.home.<domain>` |
| `CUTROOM_GATE_LOGOUT_URL` | optional: the gate's sign-out page, for example `https://auth.home.<domain>/logout`, where **Sign out** sends the browser after ending the app's session. `https` only; not set, **Sign out** ends the app's session alone. The web app reads it only with the gate's secret set |

## Advanced

| Variable | Default | What it is |
| --- | --- | --- |
| `COMPOSE_PROJECT_NAME` | `opencutroom` | names the containers; use another for a second instance |
| `CUTROOM_SUITE_NETWORK` | `open-suite` | existing Docker network `docker-compose.suite.yml` joins; setup offers it only when this is set |
| `SUITE_DB_NETWORK` | `suite-db` | existing Docker network of the suite's database server, which `docker-compose.suite-db.yml` joins |
| `CUTROOM_OPENWEBUI_NETWORK` | none, required by the file | Open WebUI's existing Docker network, which `docker-compose.openwebui.yml` joins |
| `CUTROOM_AGENT` | `on` | `off` runs without the assistant |
| `CUTROOM_ENGINE_PORT` | `4000` | the engine's loopback port in the container; `0` picks a free one, and another when that one is taken |
| `CUTROOM_FFMPEG` | `ffmpeg` | the program for the sound jobs, a path inside the container |
| `CUTROOM_CLAUDE` | `claude` | the Claude Code program the assistant runs, a path inside the container |
| `SCARLET_SOFTWARE_PROXIES` | `1` | on a server without a GPU, make small preview copies of large videos in the background; `0` turns that off. See [preview copies](../user-guide/timeline-and-transcript.md#preview-copies) |
| `RUST_LOG` | `info` | log level |

## Set for you

The image, the compose files or the desktop app set these. Writing them in `.env` changes nothing.

| Variable | Value in the web app | What it is |
| --- | --- | --- |
| `CUTROOM_BIND` | `0.0.0.0:5673` | listen address in the container |
| `CUTROOM_DATA` | `/data` | the data folder in the container |
| `CUTROOM_DB_HOST` | not set; with `docker-compose.postgres.yml`, its database container (`opencutroom-postgres`) | the PostgreSQL server. Not set, the data is in SQLite files in the data folder. The app does not start if it is set while the data folder still holds a SQLite store |
| `CUTROOM_DB_PORT` | `5432` | its port |
| `CUTROOM_DB_NAME`, `CUTROOM_DB_USER` | `opencutroom` | the database and the role |
| `CUTROOM_DB_PASSWORD_FILE` | `/run/secrets/db_password` | the file with the password. There is no plain password variable |
| `CUTROOM_STATIC` | `/app/static` | the built page |
| `CUTROOM_SCARLET` | `/app/engine/.scarlet` | the built editing engine: each package's `package.json`, `dist` and production `node_modules`, with `skills/` and `samples/` (no source) |
| `CUTROOM_ENGINE_BIN` | not set | the desktop app's engine program |
| `CUTROOM_NODE` | `node` | Node for the assistant host |
| `CUTROOM_MCP` | `/app/cutroom-mcp/dist/index.js` | our tools for the assistant |
| `CUTROOM_SKILLS` | `/app/skills` | our skills for the assistant |
| `CUTROOM_MEDIA_ROOTS` | `/media` | folders the file browser shows |
| `CUTROOM_FILMS_DIR` | `/data/films` | finished films; **Settings** can move it |
| `CUTROOM_EXPORTS_DIR` | `/data/exports` | Final Cut handoff folders |
| `CUTROOM_ACCESS_TOKEN`, `CUTROOM_ACCESS_TOKEN_FILE` | not set | the desktop app's one-time sign-in |
| `CUTROOM_GATE_SECRET_FILE` | not set; `/run/secrets/cutroom_gate_secret` with `docker-compose.gate.yml` | the gate's secret as the web app reads it at start. It does not start if the file cannot be read, holds under 32 characters or any that is not printable ASCII, or if no password is set. The desktop app ignores it |
| `CUTROOM_API_URL`, `CUTROOM_API_TOKEN` | made at start | how the assistant's tools reach the app |

## Tests

`docker-compose.test.yml` passes `ANTHROPIC_API_KEY`, or `ANTHROPIC_API_KEY_FILE`, to the app for the AI tests. Normal use signs in to Claude in **Settings** and leaves that file out. The app uses this key whenever no Anthropic key is saved in **Settings**.
