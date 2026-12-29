# Compose files

`docker-compose.yml` is the app. The other files add to it. `COMPOSE_FILE` in `.env` names the ones in use, separated by `:`, and both `./opencutroom.sh` and a plain `docker compose` read it. `./setup-opencutroom.sh` writes it.

Start the app with `./opencutroom.sh`: it also gives Compose the image's tag. That is the `VERSION` file's for the published image, and `<VERSION>-local` for one built from your checkout, so a build never stands in for the published image of the same release. A plain `docker compose up` asks for the tag `dev`, which is not published, so put the tag in front of it: `VERSION="$(cat VERSION)" docker compose up -d` (add `-local` to the tag for a build).

## Where the image comes from

Use exactly one of these lines as the start of `COMPOSE_FILE`:

| `COMPOSE_FILE` starts with | Image | Setup option |
| --- | --- | --- |
| `docker-compose.yml` | built from this checkout | `--build` |
| `docker-compose.yml:docker-compose.prod.yml` | `davidamacey/opencutroom` from Docker Hub, the tag in `VERSION` | `--prod` (the default for a new `.env`) |
| `docker-compose.yml:docker-compose.override.yml` | built from this checkout, for development | `--dev` |

`docker-compose.override.yml` turns on debug logging and serves the page from `frontend/build` and the skills from `skills/` in your checkout, read-only. Build the page once first (`cd frontend && npm run build`); after that, `./opencutroom.sh page` builds, restarts and checks it. Because Compose loads `docker-compose.override.yml` by itself when `COMPOSE_FILE` is unset, keep `COMPOSE_FILE` set.

## Optional additions

Add these after the first part:

| File | Adds | Needs |
| --- | --- | --- |
| `docker-compose.postgres.yml` | the app's [database](../operations/database.md) in PostgreSQL; setup adds it to a new `.env` | `secrets/db_password` (setup makes it) |
| `docker-compose.suite-db.yml` | the [suite's database server](../operations/database.md#use-the-suites-database-server) instead of our own; after the PostgreSQL file | the network `SUITE_DB_NETWORK` (default `suite-db`), and the password that server made, in `secrets/db_password` |
| `docker-compose.gpu.yml` | NVENC encoding and CUDA decoding for renders | an NVIDIA GPU with the NVIDIA Container Toolkit; every GPU by default; `CUTROOM_GPUS` narrows them |
| `docker-compose.openprocessor.yml` | the network OpenProcessor's API is on | `CUTROOM_OPENPROCESSOR_NETWORK` |
| `docker-compose.openspeakers.yml` | the network OpenSpeakers' API is on | `CUTROOM_OPENSPEAKERS_NETWORK` |
| `docker-compose.audio.yml` | the folder shared with the audio engine, for [sound features](../integrations/suite.md#opentranscribe-engine) | `CUTROOM_AUDIO_SHARE_HOST_DIR` and `CUTROOM_AUDIO_ENGINE_SHARE_DIR` |
| `docker-compose.engine-shared.yml` | a shared audio engine's network, with the audio file | the network `CUTROOM_ENGINE_NETWORK` (default `ot-engine-shared`) exists |
| `docker-compose.engine.yml` | our own audio engine beside the app, and its `engine-models` job, with the audio file | `ENGINE_IMAGE` (never pulled), `CUTROOM_ENGINE_MODELS_DIR`, the secret `secrets/engine_secret` in the data folder (setup makes it) |
| `docker-compose.engine-gpu.yml` | one graphics card for our own engine; after the engine file | `CUTROOM_ENGINE_GPU` |
| `docker-compose.suite.yml` | one network all the suite services share | the network `CUTROOM_SUITE_NETWORK` (default `open-suite`) exists |
| `docker-compose.openwebui.yml` | Open WebUI's network, so it reaches the [tool server](../integrations/open-webui.md) by name | `CUTROOM_OPENWEBUI_NETWORK` |
| `docker-compose.claude.yml` | your own Claude Code for the assistant, mounted read-only (the published image holds no agent program; see [AI providers](../ai-providers/overview.md#claude-code-in-the-docker-image)) | Claude Code installed on this computer; `CLAUDE_CODE_HOST_BIN` |
| `docker-compose.gate.yml` | [sign-in by the home gate](../installation/security.md#behind-the-home-gate): joins this app's own gate network, `gate_opencutroom`, and binds the host port (`CUTROOM_PORT`, 5673 unless set) to `127.0.0.1`; keep it last in `COMPOSE_FILE` | the network `gate_opencutroom` exists (the gate makes it); `CUTROOM_PUBLIC_URL` and `CUTROOM_GATE_SECRET_HOST_FILE` |

The suite addresses and keys in `.env` reach the app with any of these files; the files add the networks and the engine. For example, published images with the GPU, OpenProcessor and an engine of our own:

```bash
COMPOSE_FILE=docker-compose.yml:docker-compose.prod.yml:docker-compose.gpu.yml:docker-compose.openprocessor.yml:docker-compose.audio.yml:docker-compose.engine.yml
```

`./setup-opencutroom.sh` writes these for you. If Open WebUI is already on the suite network, the suite file is enough and `docker-compose.openwebui.yml` is not needed.

## Files you do not add for normal use

- `docker-compose.test.yml` passes an Anthropic API key from `.env` to the app for the AI tests. Normal use signs in to Claude in **Settings**.
- `docker-compose.sandbox.yml` is the assistant's shell sandbox. It is off and stays out of `COMPOSE_FILE` for now: the file says why.

## Check a combination

```bash
docker compose config --quiet && echo ok
```

prints `ok` when the files in `COMPOSE_FILE` fit together and every setting they need is in `.env`.
