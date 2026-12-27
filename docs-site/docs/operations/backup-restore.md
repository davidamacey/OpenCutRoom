# Backup and restore

Everything OpenCutRoom writes is in `CUTROOM_DATA_DIR`: its store (settings, keys, sessions, jobs and takes), the projects and their imported media, renders, generated files, films and exports, and the assistant's sign-in. Footage in the media folder is only read, so back it up with the rest of your library.

## Backup

```bash
./opencutroom.sh backup
```

It stops the app, writes the data folder to `backups/opencutroom_<time>.tar.gz`, copies `.env` beside it as `backups/opencutroom_<time>.env`, and starts the app again if it was running. Scratch files (`tmp/`) and caches (`home/.cache/`) are left out. The last line of the `.env` copy names the release that made the backup. Before stopping the app, `backup` compares the data folder's size with the free space, and asks when it may not fit.

The archive is made inside a container of the app's image, as user 1000, so it works whatever your own user id is. It needs the image (built or pulled) but not a running app.

Keep `backups/` private: it holds your keys and the password. Copy it to another disk.

## Restore

```bash
./opencutroom.sh restore backups/opencutroom_YYYYMMDD_HHMMSS.tar.gz
```

A relative path is taken from the folder you run the command in. It first reads the whole archive and refuses a file that is not a complete backup. After asking, it stops the app, unpacks the backup into a temporary folder inside the data folder, swaps it with the present contents and only then deletes those, then starts the app. If anything fails, the data and the app are left as they were. It needs free space for the backup's contents beside the present data. If it reports that the data folder may be half replaced, the app stays stopped and the previous data is in `.restore-old.*` inside the data folder.

On a new machine: clone, copy the `backups` folder over, run `cp backups/opencutroom_<time>.env .env`, check that `CUTROOM_DATA_DIR` and `CUTROOM_MEDIA_DIR` in it are right for this machine (and `CLAUDE_CODE_HOST_BIN`, if `COMPOSE_FILE` names `docker-compose.claude.yml`: setup finds this machine's Claude Code by itself when that file is missing), run `./setup-opencutroom.sh` (it keeps that `.env` and makes the folders), then restore.

## Go back after an upgrade

A newer release upgrades the store when it starts, so an older one may not open it. To go back, use the backup made before the upgrade: read its release on the last line of its `.env` copy, install that release (check out `v<version>`, or run its one-liner, see [update](update.md)), then restore that backup.

## By hand

With the app stopped (`./opencutroom.sh stop`), a copy of the data folder made by a user that can read it, plus `.env`, is a full backup too.
