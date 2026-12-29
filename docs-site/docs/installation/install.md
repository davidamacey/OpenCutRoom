# Install with Docker

## With the one-line installer

```bash
curl -fsSL https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v0.4.1/setup-opencutroom.sh | bash
cd opencutroom
./opencutroom.sh start
```

The line downloads `setup-opencutroom.sh` of one release and runs it. It needs `curl`, and it downloads the release's compose files and scripts into `./opencutroom`, then runs the steps below and pulls the published image. To build the image yourself instead, [install from a clone](#from-a-clone).

- Options go after `bash -s --`, for example `| bash -s -- --yes`.
- Run inside an existing install, it updates that one.
- `OPENCUTROOM_DIR` names another install folder. Put it before `bash`: `curl -fsSL … | OPENCUTROOM_DIR=/srv/opencutroom-app bash`.
- `OPENCUTROOM_RAW_BASE` names where the files are downloaded from, for a mirror or a test. The default is the release tag of the installer.
- `--build` and `--dev` are refused: an install without a clone has no source to build from.

## From a clone

```bash
git clone https://github.com/davidamacey/OpenCutRoom.git
cd OpenCutRoom
./setup-opencutroom.sh --build
./opencutroom.sh start
```

Leave `--build` out to use the published image of the checkout's `VERSION`.

## What setup does

`./setup-opencutroom.sh`:

1. creates `.env` from `.env.example` (readable only by you), or keeps the one that is there;
2. writes settings of `.env.example` that you give in the environment, for example `CUTROOM_DATA_DIR=/srv/opencutroom ./setup-opencutroom.sh`. It names them and asks first. With `--yes`, or with nobody to ask, it writes only `CUTROOM_*` settings and `COMPOSE_PROJECT_NAME`, and names what it left out, so that a key or a `COMPOSE_FILE` exported for other work is not stored;
3. in a new `.env`, chooses PostgreSQL for [the database](../operations/database.md) (unless `--database sqlite`, or the data folder already holds a SQLite store), and makes its password in `secrets/db_password`;
4. generates `CUTROOM_PASSWORD` when it is empty and no `CUTROOM_PASSWORD_FILE` is set, and stops if the one you gave has fewer than 12 characters. It is never printed: read it in `.env`;
5. asks for the data folder (default `./data`) and the footage folder (default `./media`), and creates them; a leading `~` is your home folder. A footage folder other than `./media` must already exist: setup asks again for one that does not. The data folder is made private (mode 700). The app runs as user 1000, so if your user has another id it prints the command that gives the folder to user 1000;
6. checks free disk space where the data folder is, and warns under 20 GB;
7. checks Docker and the compose plugin;
8. offers `docker-compose.gpu.yml` when Docker can use an NVIDIA GPU, and `docker-compose.suite.yml` when `CUTROOM_SUITE_NETWORK` names a network that exists;
9. offers `docker-compose.claude.yml` when Claude Code is installed on this computer;
10. shows the OpenProcessor, OpenSpeakers and audio engines that are running and asks before it joins one, then asks for the library keys without showing them (see [suite integrations](../integrations/suite.md#setting-them-up));
11. pulls the published image of `VERSION`, unless an image with that tag is already on this computer. The yes or no questions default to no. With `--build` or `--dev` it builds the image instead, which fetches and builds the editing engine at its pinned tag, so it takes a while.

| Option | Does |
| --- | --- |
| `--build` | build the image from this checkout (needs a clone) |
| `--prod` | use the published image of `VERSION` (the default for a new `.env`) |
| `--dev` | development: debug logs, the page and skills from this checkout (needs a clone) |
| `--database postgres\|sqlite` | where the app keeps its own data; a new `.env` uses PostgreSQL, an existing one keeps what it has |
| `--yes` | answer yes to every question |
| `--env-only` | write `.env` and the folders, then stop; Docker is not needed |
| `--new-password` | replace `CUTROOM_PASSWORD` (refused when `CUTROOM_PASSWORD_FILE` is set) |
| `--openprocessor auto\|<container>\|<address>\|none` | the photo and video library |
| `--openspeakers auto\|<container>\|<address>\|none` | voices and narration |
| `--audio-engine shared\|own\|none` | sound features: a shared engine, one of our own, or none |
| `--help` | list the options |

Running it again keeps `.env` and only fills what is missing. It also names any setting in `.env` that `.env.example` does not, which nothing reads any more. The [compose files](../configuration/compose-files.md) page says what each mode and overlay does.

`./opencutroom.sh start` returns when the app is healthy. Open `http://127.0.0.1:5673` (`CUTROOM_PORT` changes the port) and sign in with `CUTROOM_PASSWORD`.

## By hand

```bash
cp .env.example .env
chmod 600 .env
install -d -o 1000 -g 1000 -m 700 /path/to/appdata/opencutroom
```

Set at least these three in `.env`, then `./opencutroom.sh start --build`. A `.env` copied by hand uses SQLite; `./setup-opencutroom.sh --database postgres` changes that before the first start:

| Variable | What it is |
| --- | --- |
| `CUTROOM_PASSWORD` | the sign-in password, at least 12 characters |
| `CUTROOM_DATA_DIR` | a folder for projects, renders, generated files, films and exports, writable by user 1000 |
| `CUTROOM_MEDIA_DIR` | your footage, mounted read-only |

## GPU encoding and suite services

Optional compose files add to the base one. Name the files you want in `COMPOSE_FILE` in `.env`, and `./opencutroom.sh` and `docker compose` use them:

```bash
COMPOSE_FILE=docker-compose.yml:docker-compose.gpu.yml:docker-compose.openprocessor.yml
```

- `docker-compose.gpu.yml` gives renders NVENC encoding and CUDA decoding on every NVIDIA GPU, or on those `CUTROOM_GPUS` names. See [Several GPUs](#several-gpus).
- `docker-compose.openprocessor.yml`, `docker-compose.openspeakers.yml`, the audio and engine files and `docker-compose.suite.yml` reach the [suite services](../integrations/suite.md). Setup writes them; the [compose files](../configuration/compose-files.md#optional-additions) page lists what each needs.
- `docker-compose.openwebui.yml` joins Open WebUI's network for the [tool server](../integrations/open-webui.md).

## Several GPUs

With more than one NVIDIA GPU, the engine counts them when it first renders on one and sends each preview section, proxy
or export run to the GPU with the fewest runs. A run decodes and encodes on the same GPU. The engine log says
`cuda_devices=N` once it has counted them.

To keep the app to some GPUs, list their host numbers (as `nvidia-smi -L` shows them) in `.env`, then restart:

```bash
CUTROOM_GPUS=0,2
```

Inside the container those GPUs are numbered from 0 again. GeForce cards have a limit on encoding sessions at once,
which the driver sets; when one refuses a session, the engine sends it no more than it held, and the rest go to the
other GPUs. To see which GPUs are encoding while a preview renders:

```bash
nvidia-smi --query-gpu=index,name,encoder.stats.sessionCount --format=csv
```

## Access from other computers

By default the port listens on this computer only. To reach it from your home network, set `CUTROOM_BIND_ADDR=0.0.0.0` in `.env` and run `./opencutroom.sh restart`.

There is one password and the connection is plain HTTP, so anyone on that network can read it in transit. Use it on a network you trust, and never forward the port to the internet. To encrypt it, turn on [HTTPS](security.md#https-on-the-home-network), which a browser on another computer also needs for [dictation](../user-guide/dictation.md). For anything wider, put a reverse proxy with TLS in front. It has to pass on the original `Host` header and WebSocket connections, because requests from another origin are refused. See [security](security.md).

## Next

[Make your first project](../getting-started/first-project.md). To update later, see [update](../operations/update.md).
