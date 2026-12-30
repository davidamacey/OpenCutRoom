# The database

OpenCutRoom keeps its own data in a database: settings, keys, sign-in sessions, jobs and takes. Projects, timelines and media are not in it; they are files in `CUTROOM_DATA_DIR`.

| Install | Database |
| --- | --- |
| a new Docker install | PostgreSQL, in a container of its own (`docker-compose.postgres.yml`) |
| an install made by an earlier release | SQLite files in the data folder, until you [move it](#move-from-sqlite-to-postgresql) |
| the desktop app | SQLite files in its data folder |

## The PostgreSQL container

Setup adds `docker-compose.postgres.yml` to `COMPOSE_FILE` in a new `.env`; `--database sqlite` leaves it out.

- The `postgres` service is on an internal network with no published port. Only the app reaches it.
- Its data is in the Docker volume `<project>_pgdata` (`opencutroom_pgdata` unless `COMPOSE_PROJECT_NAME` says otherwise). To keep it in a folder of your choice, for example on a fast disk, set `CUTROOM_DB_DIR` in `.env` before the first start.
- Its password is in `secrets/db_password` in the install folder. Setup makes it once and never replaces it, as PostgreSQL stores it when it first starts. Its folder is private to you (mode 700); the file itself is mode 644, so that the containers' users can read it.
- `./opencutroom.sh logs postgres` shows its log, and `docker compose exec postgres psql` opens a session.

[Backup and restore](backup-restore.md) covers the database with the data folder.

### A lost password file

With the volume there and `secrets/db_password` gone, setup stops. Put the file back. If it is lost, give the database a new password: make the file, then set the same value in the database.

```bash
mkdir -p -m 700 secrets && openssl rand -hex 24 > secrets/db_password && chmod 644 secrets/db_password
VERSION="$(cat VERSION)" docker compose up -d --wait postgres
docker compose exec postgres psql
```

In `psql`, type `\password`, paste the file's value twice, then `\q`.

## Move from SQLite to PostgreSQL

An install updated from an earlier release keeps working on SQLite. To move it:

```bash
./opencutroom.sh database move
```

It:

1. checks the free space, makes the password file, starts `postgres` and checks that its database is empty;
2. stops the app and writes a [backup](backup-restore.md) of the data folder;
3. copies every setting, key, session, job and take in one transaction, reads them back and compares them;
4. renames `cutroom.sqlite` and `tool_keys.sqlite` to `*.moved` in the data folder, adds `docker-compose.postgres.yml` to `COMPOSE_FILE` and starts the app.

If nothing could be moved, the install is left on SQLite as it was, and the reason is printed. If the command is cut off, or cannot tell whether the data arrived, the app stays stopped: run the same command again, and it finishes and starts the app. A command that was killed can leave its container still working; until it has ended, `./opencutroom.sh` says so and does nothing. Wait, then run the command again.

### A database that is not empty

A move fills an empty database only. One that already holds data is refused before the app is stopped. If nothing in it is needed (for example, it is what an earlier move left before `undo-move`), empty it and run the move again:

- our own server, by deleting its volume: `docker rm -f opencutroom-postgres && docker volume rm opencutroom_pgdata`
- the suite's server, by dropping the schema: `docker compose up -d --wait postgres && docker compose exec postgres psql -c 'DROP SCHEMA cutroom CASCADE'`

With another `COMPOSE_PROJECT_NAME`, its name takes the place of `opencutroom`; the command prints the exact line.

After a move, the app does not start without the database: started with `docker-compose.postgres.yml` missing from
`COMPOSE_FILE`, it says so instead of opening an empty library.

### Go back

```bash
./opencutroom.sh database undo-move
```

It asks first, as **settings, jobs and takes made since the move are lost**. It renames the files back, takes the database files out of `COMPOSE_FILE` and starts the app. Projects, timelines and media are not touched. The database is kept; [empty it](#a-database-that-is-not-empty) before you move again.

## Use the suite's database server

[OpenSuite](../integrations/suite.md) has one PostgreSQL server that its apps can share, each with a database of its own. It is opt-in. In the OpenSuite checkout, on the same computer:

```bash
platform/suite-db.sh up
platform/suite-db.sh provision opencutroom
```

Then, in the OpenCutRoom install folder, take the password that made and name both files in `.env`:

```bash
mkdir -p -m 700 secrets
cp /path/to/OpenSuite/platform/secrets/opencutroom_db_password secrets/db_password
chmod 644 secrets/db_password
```

```bash
COMPOSE_FILE=docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.suite-db.yml
```

With `docker-compose.suite-db.yml`, the app joins the suite's `suite-db` network (`SUITE_DB_NETWORK` names another) and the `postgres` service runs no server of its own: it is the client that `backup` and `restore` use.

- **A new install:** do this before the first start.
- **An install on SQLite:** do this, then `./opencutroom.sh database move`.
- **An install on its own PostgreSQL:** run `./opencutroom.sh backup` first, then do this and `./opencutroom.sh restore` that backup. Delete the old volume when you are satisfied.
