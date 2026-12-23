# Install with Docker

## Install

```bash
git clone https://github.com/davidamacey/OpenCutRoom.git
cd OpenCutRoom
cp .env.example .env
```

Edit `.env` and set at least these three:

| Variable | What it is |
| --- | --- |
| `CUTROOM_PASSWORD` | the sign-in password, at least 12 characters |
| `CUTROOM_DATA_DIR` | a folder for projects, renders, generated files, films and exports, writable by user 1000 |
| `CUTROOM_MEDIA_DIR` | your footage, mounted read-only |

Then start:

```bash
./opencutroom.sh up --build
```

Open `http://127.0.0.1:5673` and sign in. The first start builds the image, which fetches and builds the editing engine, so it takes a while.

## GPU encoding and suite services

Optional compose files add to the base one. Name the files you want in `.env`, and `./opencutroom.sh` and `docker compose` use them:

```bash
COMPOSE_FILE=docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml
```

- `docker-compose.gpu.yml` gives renders NVENC and CUDA decoding on the GPU named by `CUTROOM_GPU`.
- `docker-compose.suite.yml` joins the Docker network named by `CUTROOM_SUITE_NETWORK`, which must already exist, so the [suite services](../integrations/suite.md) can be reached by service name.
- `docker-compose.audio.yml`, after the suite file, mounts the folder shared with the audio engine for [sound clean-up](../configuration/environment-variables.md#sound-clean-up-and-separation).

## Access from other computers

By default the port listens on this computer only. To reach it from your home network, set `CUTROOM_BIND_ADDR=0.0.0.0` in `.env` and restart.

There is one password and the connection is plain HTTP, so anyone on that network can read it in transit. Use it on a network you trust, and never forward the port to the internet. For anything wider, put a reverse proxy with TLS in front. It has to pass on the original `Host` header and WebSocket connections, because requests from another origin are refused.

## Next

[Make your first project](../getting-started/first-project.md). To update later, see [backup and update](../operations/backup-and-update.md).
