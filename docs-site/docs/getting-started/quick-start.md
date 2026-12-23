# Quick start

You need Linux x86_64 with Docker Engine and the Compose plugin. See [requirements](../installation/requirements.md).

```bash
curl -fsSL https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v0.0.1/setup-opencutroom.sh | bash
cd opencutroom
./opencutroom.sh start
```

Setup writes `.env` with a generated password, makes the data and footage folders, and pulls the published image. Press Enter to take each default; `| bash -s -- --yes` answers every question for you.

The one-liner works from the first release on. No release is published yet, so for now clone and build the image (this needs `git`):

```bash
git clone https://github.com/davidamacey/OpenCutRoom.git
cd OpenCutRoom
./setup-opencutroom.sh --build
./opencutroom.sh start
```

When `start` returns, open `http://127.0.0.1:5673` and sign in with `CUTROOM_PASSWORD` from `.env`.

Then:

1. Open **Settings** and set up an [AI provider](../ai-providers/overview.md) for the assistant. Editing by hand works without one.
2. Put footage in the footage folder (`CUTROOM_MEDIA_DIR`), or point it at your library.
3. [Make your first project](first-project.md).

`./opencutroom.sh help` lists the other commands. The [installation guide](../installation/install.md) explains every step and option.
