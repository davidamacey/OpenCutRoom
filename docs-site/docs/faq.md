# FAQ

## What is the password?

`CUTROOM_PASSWORD` in `.env`. `./setup-opencutroom.sh` generated it and never prints it. To choose your own, change it there (at least 12 characters) and run `./opencutroom.sh restart`; `./setup-opencutroom.sh --new-password` makes a new random one.

## Does it need a GPU?

No. Without one, renders use the CPU, and large videos get [smaller preview copies](user-guide/timeline-and-transcript.md#preview-copies) in the background so they play better. With an NVIDIA GPU and `docker-compose.gpu.yml`, they use NVENC. Generation runs on whatever serves your models through Hearth, not in OpenCutRoom.

## Does it need an AI model?

Only for the assistant. Editing by hand, transcripts and exports work without one. See [AI providers](ai-providers/overview.md).

## Does my footage leave my machine?

Not unless you choose a cloud model or a cloud service: then what the assistant reads and looks at goes to that provider. A local model keeps it on your network. See [security](installation/security.md#data-that-can-leave-your-machine).

## Can I open it from another computer?

Yes, on a network you trust: set `CUTROOM_BIND_ADDR` and restart. See [access from other computers](installation/install.md#access-from-other-computers). Never forward the port to the internet.

## Is my original footage changed?

No. The media folder is mounted read-only. Imports, renders and films are written to the data folder.

## Where is my data, and how do I back it up?

In `CUTROOM_DATA_DIR`, and, in a new Docker install, settings, keys, jobs and takes in [the database](operations/database.md). `./opencutroom.sh backup` writes both to `backups/`. See [backup and restore](operations/backup-restore.md).

## Is there a published image or an installer?

Both: a [one-line installer](installation/install.md#with-the-one-line-installer) that uses the published image, or a clone with `./setup-opencutroom.sh --build` to build it yourself. The desktop app is built with the scripts in [desktop](installation/desktop.md).

## Can I finish an edit in Final Cut Pro?

Yes: export a Final Cut handoff folder. See [exports](user-guide/exports.md).

## How does it relate to Scarlet?

The editing engine is [Scarlet](https://github.com/Forward-Future/scarlet)'s, built unchanged from a pinned release apart from fixes in `engine/patches/`. OpenCutRoom adds the interface, the sign-in, the suite connections, generation and the exports.
