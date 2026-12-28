# Backup and restore

OpenCutRoom writes to `CUTROOM_DATA_DIR` and to [its database](database.md). The database holds its settings, keys, sessions, jobs and takes: in a new Docker install it is PostgreSQL, and otherwise SQLite files inside the data folder. The data folder holds the projects and their imported media, renders, generated files, films and exports, and the assistant's sign-in. Footage in the media folder is only read, so back it up with the rest of your library.

## Backup

```bash
./opencutroom.sh backup
```

It stops the app, writes the data folder to `backups/opencutroom_<time>.tar.gz` (on PostgreSQL with a dump of the database in it, as `database.dump`), copies `.env` beside it as `backups/opencutroom_<time>.env`, and starts the app again if it was running. Scratch files (`tmp/`), caches (`home/.cache/`) and the downloaded models (`library/models/`, about 1 GB) are left out: the engine downloads a missing model again when it needs it. The last line of the `.env` copy names the release that made the backup. Before stopping the app, `backup` compares the data folder's size with the free space, and asks when it may not fit.

The archive is made inside a container of the app's image, as user 1000, so it works whatever your own user id is. It needs the image (built or pulled) but not a running app. On PostgreSQL the database stays up while the app is stopped, and one that was not running is started for the backup and stopped again.

Keep `backups/` private: it holds your keys and the password. Copy it to another disk.

## Restore

```bash
./opencutroom.sh restore backups/opencutroom_YYYYMMDD_HHMMSS.tar.gz
```

A relative path is taken from the folder you run the command in. It first reads the whole archive and refuses a file that is not a complete backup. After asking, it stops the app, unpacks the backup into a temporary folder inside the data folder, swaps it with the present contents and only then deletes those, then starts the app. If anything fails, the data and the app are left as they were. It needs free space for the backup's contents beside the present data. The models the install has already downloaded are kept, also when an older backup holds models of its own. If it reports that the data folder may be half replaced, the app stays stopped and the previous data is in `.restore-old.*` inside the data folder.

On PostgreSQL the data folder and the database are replaced together. The database is loaded in one transaction, after the present one was dumped to `backups/before-restore_<time>.dump`; if the restore fails, that dump is loaded again. It is deleted once the two agree. If it cannot be loaded back, the app stays stopped, and the dump is kept and named.

A backup restores only onto the same kind of database: one made on SQLite onto SQLite, one made on PostgreSQL onto PostgreSQL. To bring a SQLite backup to PostgreSQL, restore it into an install on SQLite (take `docker-compose.postgres.yml` out of `COMPOSE_FILE`), then run `./opencutroom.sh database move`.

On a new machine: clone, copy the `backups` folder over, run `cp backups/opencutroom_<time>.env .env`, check that `CUTROOM_DATA_DIR` and `CUTROOM_MEDIA_DIR` in it are right for this machine (and `CLAUDE_CODE_HOST_BIN`, if `COMPOSE_FILE` names `docker-compose.claude.yml`: setup finds this machine's Claude Code by itself when that file is missing), run `./setup-opencutroom.sh` (it keeps that `.env` and makes the folders), then restore.

## A command that was killed

A backup, restore or move works in one-off containers, and Ctrl-C stops them. A killed command or a lost session can leave one working. Until it has ended, the commands that would disturb it say which container it is and do nothing: wait, then run the command again.

## Go back after an upgrade

A newer release upgrades the database when it starts, so an older one may not open it. To go back, use the backup made before the upgrade: read its release on the last line of its `.env` copy, install that release (check out `v<version>`, or run its one-liner, see [update](update.md)), then restore that backup.

## By hand

On SQLite, with the app stopped (`./opencutroom.sh stop`), a copy of the data folder made by a user that can read it, plus `.env`, is a full backup too. On PostgreSQL it lacks the database: use `./opencutroom.sh backup`.
