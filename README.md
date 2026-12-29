# OpenCutRoom

A self-hosted video editor you can talk to. Describe an edit, review each change against the original, and finish by hand or hand off to Final Cut.

Inspired by, and built on, [Scarlet](https://github.com/Forward-Future/scarlet), the open-source AI video editor by Forward Future (MIT). Its engine runs our timeline, rendering, change review and assistant.

Documentation: <https://davidamacey.github.io/OpenCutRoom/> (source in [`docs-site/`](docs-site/README.md)).

**Status:** in development, with [releases](https://github.com/davidamacey/OpenCutRoom/releases): a Docker image; Linux desktop packages come with some releases. The design is in [`docs/design/00_plan.md`](docs/design/00_plan.md).

![Words are cut in the transcript and the video is cut with them; the assistant is asked for a change, which is played before and after and kept](docs-site/static/img/home/demo.gif)

![The editor: media, player, transcript and timeline](docs-site/static/img/screenshots/editor.jpg)

| Review a change before keeping it | Cut between two camera angles |
| --- | --- |
| ![A proposed change with Before and After](docs-site/static/img/screenshots/review.jpg) | ![The Cameras tab with two angles](docs-site/static/img/screenshots/cameras.jpg) |

Footage: *Tears of Steel*, (C) Blender Foundation | mango.blender.org, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

## What it does

- **Ask:** type an edit or [dictate it](docs-site/docs/user-guide/dictation.md) (Send works while you are still talking), run a skill, or press a one-click edit such as remove silences or make a vertical short.
- **Review:** every change the assistant makes plays before and after. Keep it, send it back with a note, or reject it.
- **Edit by hand:** a multi-track timeline with ripple, roll, slip and slide trims, cutting by transcript, and a clip inspector for sound, colour, picture, transitions, captions and the view into 360° footage.
- **Work on a whole scene:** [compound clips](docs-site/docs/user-guide/timeline-and-transcript.md#compound-clips) make several clips one, and [adjustment clips](docs-site/docs/user-guide/timeline-and-transcript.md#adjustment-clips) grade, move, crop, mask and blend everything under them.
- **Teach a style:** [learn one](docs-site/docs/user-guide/styles.md) from videos you have finished, read what it learned and use it on new ones.
- **Transcribe:** built into the web and desktop app; an [OpenTranscribe engine](docs-site/docs/integrations/suite.md#opentranscribe-engine) adds sound clean-up, separation and sound facts.
- **Generate:** pictures, video, music and sound effects from models on your own hardware, including filling a gap between two clips.
- **Use your library:** start from an OpenProcessor album or moment, and send finished films back.
- **Export:** MP4, SRT and VTT captions, EDL and OTIO, or a Final Cut handoff folder.
- **Choose the model:** a Claude subscription, an API key, or a model on your own hardware.
- **AI masks:** pick a person or a thing and have a [mask follow it](docs-site/docs/user-guide/masks.md). The editor side is built, but it needs a mask service that OpenCutRoom does not ship and none exists yet, so the feature is off.

A new Docker install keeps the app's own data in [PostgreSQL](docs-site/docs/operations/database.md); an updated install stays on SQLite until you run `./opencutroom.sh database move`. Without a GPU, large footage gets [preview copies](docs-site/docs/user-guide/timeline-and-transcript.md#preview-copies) in the background so that it plays better.

It is not a replacement for Final Cut Pro or DaVinci Resolve. There is no node compositing and there are no plugins.

The editing engine is [Scarlet](https://github.com/Forward-Future/scarlet)'s (MIT), built from a pinned release with our fixes and added features kept as patches in `engine/patches/`. OpenCutRoom is a Svelte 5 interface over it, with a small Rust service for sign-in, the engine proxy, suite connections, generation and exports. It ships as a Docker web app and a Tauri desktop app from one codebase.

## Requirements

- Linux x86_64 with Docker Engine and the Compose plugin.
- `bash`, and `curl` for the one-line installer or `git` for a clone.
- A data folder that user 1000 can write to, and a footage folder (mounted read-only).
- For the assistant: [Claude Code](https://code.claude.com/docs/en/setup) installed on this computer (setup finds it), whichever model you choose. Editing by hand, transcripts and exports work without it.
- Optional: an NVIDIA GPU with the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html) for hardware encoding.

The desktop app is for Linux, Windows and macOS; see [its guide](docs-site/docs/installation/desktop.md).

## Install

One line, without a clone (it needs `curl`). It downloads the release's compose files and scripts into `./opencutroom`
(or the folder `OPENCUTROOM_DIR` names), writes `.env` with a new password, makes the data and footage folders, checks
Docker, the GPU and the disk, offers the suite services that are running, and pulls the published image:

```bash
curl -fsSL https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v0.5.0/setup-opencutroom.sh | bash
cd opencutroom
./opencutroom.sh start
```

Options go after `bash -s --`, for example `| bash -s -- --yes` to install without questions.

To build the image yourself instead, install from a clone. The build fetches and builds the editing engine at its
pinned tag and takes a while:

```bash
git clone https://github.com/davidamacey/OpenCutRoom.git
cd OpenCutRoom
./setup-opencutroom.sh --build
./opencutroom.sh start
```

Without `--build`, a new `.env` uses the published image of the checkout's `VERSION`. `./setup-opencutroom.sh --help`
lists the options; any setting of `.env.example` can also be given in the environment
(`CUTROOM_DATA_DIR=/srv/opencutroom ./setup-opencutroom.sh`). The full guide is in
[installation](docs-site/docs/installation/install.md).

## First start

`./opencutroom.sh start` returns when the app is healthy. Open `http://127.0.0.1:5673` and sign in with
`CUTROOM_PASSWORD` from `.env` (setup generated it and never prints it). `./opencutroom.sh health` shows its state and
`./opencutroom.sh help` lists the other commands.

Create a project (or the sample project), add footage, then ask the assistant for an edit and review it. The assistant
needs a model: set one up under **Settings**. See [your first project](docs-site/docs/getting-started/first-project.md).

## GPU, suite and Open WebUI

`COMPOSE_FILE` in `.env` names the compose files in use; setup offers the first two when it finds them:

```bash
COMPOSE_FILE=docker-compose.yml:docker-compose.gpu.yml:docker-compose.openprocessor.yml
```

- `docker-compose.gpu.yml` adds NVENC encoding.
- `./setup-opencutroom.sh` finds [OpenProcessor](https://github.com/davidamacey/OpenProcessor) and an [OpenTranscribe](https://github.com/attevon-llc/OpenTranscribe) engine that are running and joins them when you say so, or runs an engine of its own. It also finds OpenSpeakers; Hearth is given in Settings. See [suite integrations](docs-site/docs/integrations/suite.md).
- `docker-compose.openwebui.yml` joins Open WebUI's network for the [tool server](docs-site/docs/integrations/open-webui.md).

Every file is described in [compose files](docs-site/docs/configuration/compose-files.md).

## Update

Make a [backup](#backup-and-restore) first.

With the published image, `./opencutroom.sh update` pulls the image of the installed release and restarts. To move to a
newer release after a one-line install, first run that release's one-liner from the folder above `opencutroom`: it
replaces the compose files and scripts and keeps `.env`. In a clone, check out the release's tag.

A clone that builds the image:

```bash
git pull
./opencutroom.sh update
```

`update` then rebuilds the image from the checkout with newer base images and restarts. See
[update](docs-site/docs/operations/update.md).

## Backup and restore

OpenCutRoom writes to `CUTROOM_DATA_DIR` and, in a new install, to a PostgreSQL database. This stops the app, writes the
data folder and the database to `backups/opencutroom_<time>.tar.gz` with a copy of `.env` beside it, and starts it
again:

```bash
./opencutroom.sh backup
./opencutroom.sh restore backups/opencutroom_YYYYMMDD_HHMMSS.tar.gz
```

Keep backups private: they hold the password and your keys. See [backup and restore](docs-site/docs/operations/backup-restore.md).

## Uninstall

`./opencutroom.sh purge` removes the containers; the data folder and the database volume are kept. Then remove the image
(`docker image rm davidamacey/opencutroom:<version>`), and delete the data folder and the volume (`docker volume rm
opencutroom_pgdata`) if you no longer want the projects, films and keys in them. See [uninstall](docs-site/docs/operations/uninstall.md).

## A second instance

Use another clone with its own `COMPOSE_PROJECT_NAME`, data folder, and `CUTROOM_BIND_ADDR` or `CUTROOM_PORT` (the
host port, 5673 unless set). See [a second instance](docs-site/docs/operations/second-instance.md).

## Desktop app

The same editor in one window, with the server, the editing engine, the assistant host and a headless browser for
captions inside the app. The server is reachable only from your own computer, so there is no sign-in page.

| System | Packages |
| --- | --- |
| Linux x86_64 | `.deb`, AppImage |
| Windows x64 | installer |
| macOS 13.5 or later | `.app`, dmg |

The newest Linux packages are with release [0.2.1](https://github.com/davidamacey/OpenCutRoom/releases/tag/v0.2.1) (later releases ship the Docker image alone for now). They need glibc 2.39
or newer (Ubuntu 24.04, Debian 13). For Windows and macOS you build your own for now:
[`apps/desktop/README.md`](apps/desktop/README.md) has the steps, the tools each system needs and signing.
[The desktop guide](docs-site/docs/installation/desktop.md) has how it differs from the web app. Claude Code is not bundled: install it, and the app finds it on your `PATH`.

## Security

There is one password and plain HTTP, and the port listens on this computer only unless you change `CUTROOM_BIND_ADDR`. Use it on a network you trust and never expose it to the internet. Read [SECURITY.md](SECURITY.md).

A cloud model receives what the assistant reads and looks at. A local model keeps it on your network. See [AI providers](docs-site/docs/ai-providers/overview.md).

## Development

`./setup-opencutroom.sh --dev` sets up development. [CONTRIBUTING.md](CONTRIBUTING.md) has the layout, setup and checks; [`CLAUDE.md`](CLAUDE.md) the commands and layout. [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) applies to all project spaces.

## Licence

[GNU Affero General Public License v3.0 or later](LICENSE), the same as the other apps in the suite. If you run a
changed copy as a service for other people, you must offer them your changes.

Every running copy links to its source in Settings > About and under the sign-in form. The source is this repository;
a release's source is its tag.

Scarlet's code, used, patched (`engine/patches/`) and copied here, stays under its own MIT licence. [NOTICE](NOTICE)
lists what OpenCutRoom includes and ships, with Scarlet's licence in full. The image and the desktop packages carry the
licence, NOTICE and every third-party licence, shown in Settings > About and served at `/licenses/`; see
[About and licences](docs-site/docs/about.md).
