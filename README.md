# OpenCutRoom

A self-hosted video editor you can talk to. Describe an edit, review each change against the original, and finish by hand or hand off to Final Cut.

Documentation: [`docs-site/`](docs-site/README.md) (not published yet).

**Status:** in development, with no release yet. The design is in [`docs/design/00_plan.md`](docs/design/00_plan.md).

## What it does

- **Ask:** describe an edit in chat, run a skill, or press a one-click edit such as remove silences or make a vertical short.
- **Review:** every change the assistant makes plays before and after. Keep it, send it back with a note, or reject it.
- **Edit by hand:** a multi-track timeline with ripple, roll, slip and slide trims, cutting by transcript, a clip inspector for sound, picture, transitions and captions, and versions in other shapes.
- **Generate:** pictures and video from a model on your own hardware, including filling a gap between two clips.
- **Use your library:** start from an OpenProcessor album or moment, and send finished films back.
- **Export:** MP4, SRT and VTT captions, or a Final Cut handoff folder.
- **Choose the model:** a Claude subscription, an API key, or a model on your own hardware.

It is not a replacement for Final Cut Pro or DaVinci Resolve. There is no node compositing and there are no plugins.

The editing engine is [Scarlet](https://github.com/Forward-Future/scarlet)'s (MIT), built unchanged from a pinned tag apart from the fixes in `engine/patches/`. OpenCutRoom is a Svelte 5 interface over it, with a small Rust service for sign-in, the engine proxy, suite connections, generation and exports. It ships as a Docker web app and a Tauri desktop app from one codebase.

## Requirements

- Linux x86_64 with Docker Engine and the Compose plugin.
- `git`, `bash`, `tar` and `curl`, to fetch and build the engine.
- A data folder that user 1000 can write to, and a footage folder (mounted read-only).
- Optional: an NVIDIA GPU with the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html) for hardware encoding.

The desktop app is for Linux, Windows and macOS; see [its guide](docs-site/docs/installation/desktop.md).

## Install

```bash
git clone https://github.com/davidamacey/OpenCutRoom.git
cd OpenCutRoom
cp .env.example .env        # set CUTROOM_PASSWORD, CUTROOM_DATA_DIR and CUTROOM_MEDIA_DIR
engine/prepare.sh           # build Scarlet at the pinned tag
./opencutroom.sh up --build
```

Open `http://127.0.0.1:5673` and sign in. The full guide is in [installation](docs-site/docs/installation/docker.md).

## First start

Create a project (or the sample project), add footage, then ask the assistant for an edit and review it. The assistant needs a model: set one up under **Settings**. See [your first project](docs-site/docs/getting-started/first-project.md).

`./opencutroom.sh help` lists the other commands.

## GPU and suite services

Optional compose files are named in `.env`:

```bash
COMPOSE_FILE=docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml
```

The GPU file adds NVENC encoding. The suite file joins an existing Docker network to reach [OpenProcessor](https://github.com/davidamacey/OpenProcessor), Hearth and the [OpenTranscribe](https://github.com/attevon-llc/OpenTranscribe) engine. See [suite integrations](docs-site/docs/integrations/suite.md).

## Security

There is one password and plain HTTP, and the port listens on this computer only unless you change `CUTROOM_BIND_ADDR`. Use it on a network you trust and never expose it to the internet. Read [SECURITY.md](SECURITY.md).

A cloud model receives what the assistant reads and looks at. A local model keeps it on your network. See [AI providers](docs-site/docs/ai-providers/overview.md).

## Update and backup

Everything OpenCutRoom writes is under `CUTROOM_DATA_DIR`. Back that folder and `.env` up first, then:

```bash
git pull
engine/prepare.sh
./opencutroom.sh update
```

See [backup, update and uninstall](docs-site/docs/operations/backup-and-update.md).

## Development

[CONTRIBUTING.md](CONTRIBUTING.md) has the layout, setup and checks. [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) applies to all project spaces.

## Licence

[GNU Affero General Public License v3.0 or later](LICENSE), the same as the other apps in the suite. If you run a
changed copy as a service for other people, you must offer them your changes.

Scarlet's code, used and copied here, stays under its own MIT licence.

Third-party notices, including Scarlet's MIT licence, are in [NOTICE](NOTICE).
