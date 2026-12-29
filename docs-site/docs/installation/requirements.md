# Requirements

## Web app

- A Linux x86_64 machine with Docker Engine and Docker Compose 2.24.4 or newer. Setup stops on any other system or processor. Windows with WSL2 counts as Linux, but it has not been tested.
- The system's Docker daemon, not rootless mode. With SELinux enforcing, the data and media folders may need the `container_file_t` label; setup prints the command.
- A new install also runs a PostgreSQL container, from the official `postgres` image, which is downloaded with the app.
- `bash`, and `curl` for the one-line installer. To install from a clone you need `git`; building the image there fetches and builds the editing engine, so it needs network access.
- A folder for OpenCutRoom's data that user 1000 can write to, and a folder of footage, which is mounted read-only.
- Disk space for renders and generated files. They grow with your projects.
- Optional: an NVIDIA GPU with the [NVIDIA Container Toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html), for hardware video encoding and decoding.
- A current browser. Use it on the same machine, or see [LAN access](install.md#access-from-other-computers).

## Desktop app

Linux x86_64, Windows x64 or macOS 13.5 or later. The Linux packages need glibc 2.39 or newer: Ubuntu 24.04, Debian 13 or later. They do not start on Ubuntu 22.04 or Debian 12. See [desktop](desktop.md).

## For the assistant

One of the [AI providers](../ai-providers/overview.md), and for the web app Claude Code installed on the computer, whichever provider you choose: the published image holds no agent program ([how to add it](../ai-providers/overview.md#claude-code-in-the-docker-image)). Editing by hand, transcripts and exports work without either.

## Optional services

Sound clean-up and separation, generation and the photo and video library come from [other self-hosted apps](../integrations/suite.md). OpenCutRoom works without them: the web app transcribes by itself.
