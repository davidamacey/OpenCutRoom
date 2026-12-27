# Troubleshooting

Start with `./opencutroom.sh health` and `./opencutroom.sh logs`. Running `./setup-opencutroom.sh` again is safe: it keeps `.env`, fills what is missing and names settings that nothing reads.

## It does not start

When `start` fails it prints the app's last 30 log lines; `./opencutroom.sh logs` shows the rest.

- **"needs Linux on x86_64":** the web app's image is built for that only. Use the [desktop app](../installation/desktop.md) elsewhere.
- **"Docker Compose … is too old":** [update Compose](https://docs.docker.com/compose/install/) to 2.24.4 or newer.
- **"your user is not allowed to use Docker":** add it to the `docker` group, then sign out and in again. "The Docker daemon is not reachable" means it is not running.
- **Rootless Docker:** not supported, as the app's user 1000 is mapped to another user. Use the system's daemon (`docker context use default`).
- **SELinux refuses the folders:** `sudo chcon -Rt container_file_t <data folder> <media folder>`.
- **The GPU is gone:** run setup again; it takes `docker-compose.gpu.yml` out of `COMPOSE_FILE`. With a card that Docker cannot use, it links the NVIDIA Container Toolkit guide.
- **"no .env here":** run `./setup-opencutroom.sh` first.
- **"set it in .env":** `CUTROOM_DATA_DIR` or `CUTROOM_MEDIA_DIR` is missing, or `docker-compose.audio.yml` is in use without its two folders.
- **"set CUTROOM_PASSWORD" in the logs:** no password is set, in `CUTROOM_PASSWORD` or `CUTROOM_PASSWORD_FILE`.
- **A `_FILE` "could not be read":** the path is inside the container and must name a small file there. Comment the variable out if you do not use it.
- **"Claude Code is not at …":** `docker-compose.claude.yml` mounts your Claude Code, and the file in `CLAUDE_CODE_HOST_BIN` is gone. Claude Code deletes old versions as it updates itself. `./opencutroom.sh` and setup look for the present one on your `PATH`; if you see this, install Claude Code again or take that file out of `COMPOSE_FILE`. If the app does not come back after a reboot, `./opencutroom.sh start` repairs the path.
- **The password is refused at start:** it must be at least 12 characters.
- **Permission errors under `/data`:** user 1000 can't write to the data folder. Run the `install -d -o 1000 -g 1000 -m 700` line that setup printed.
- **`frontend/build` is missing:** `docker-compose.override.yml` (development) serves the page from your checkout; run `npm run build` in `frontend/` first, or use `./setup-opencutroom.sh --build`.
- **The build fails while fetching the engine:** the image build downloads the pinned source, so the host needs network access.
- **The suite network is missing:** create it, start the other app first, or leave `docker-compose.suite.yml` out of `COMPOSE_FILE`.

## It is unhealthy or still starting

The app reports healthy only when the editing engine is ready. Allow a minute and a half after a start, then read the logs.

## The browser cannot reach it

The port listens on `127.0.0.1` unless `CUTROOM_BIND_ADDR` says otherwise. See [access from other computers](../installation/install.md#access-from-other-computers).

**"Requests from another site are refused"** means the address in the browser does not match the `Host` the app received. Check what your reverse proxy passes on.

## The assistant

- **"No assistant is connected":** set up a [provider](../ai-providers/overview.md) in **Settings** and use its test button.
- **A local model does not answer:** its address has to be reachable from inside the container, not only from your browser.

## Suite services

Each card in **Settings** says **Connected**, **Not set up** or **Unreachable** with the reason. In Docker, check that the suite compose file is in use.

## A black source monitor

"This file cannot be played" means neither the preview copy nor the original plays in this browser. Try another browser, or wait for the preview copy and reopen the file.

## Captions or graphics fail to render

The headless browser that draws them needs its sandbox. In Docker, keep the security options of `docker-compose.yml`. On the desktop, see [desktop](../installation/desktop.md#differences-from-the-web-app).
