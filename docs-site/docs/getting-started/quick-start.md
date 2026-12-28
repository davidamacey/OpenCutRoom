# Quick start

You need Linux x86_64 with Docker Engine and the Compose plugin. See [requirements](../installation/requirements.md).

```bash
curl -fsSL https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v0.3.0/setup-opencutroom.sh | bash
cd opencutroom
./opencutroom.sh start
```

Setup writes `.env` with a generated password and makes the data and footage folders. It asks for the two folders, where Enter takes the default, and then yes or no questions (the GPU, your Claude Code, the suite services that are running, pulling the image), where Enter means no; `./opencutroom.sh start` pulls the image if you did not. `| bash -s -- --yes` takes the defaults and answers yes to every question.

To build the image yourself instead, clone and build it (this needs `git`):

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
