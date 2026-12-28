# Commands

`./opencutroom.sh` wraps `docker compose` for the installation in its folder. It needs `.env` (run `./setup-opencutroom.sh` first), and uses the compose files named by `COMPOSE_FILE` there. The command names are the same as the sibling apps' (`openaudio.sh`, `openspeakers.sh`).

| Command | What it does |
| --- | --- |
| `./opencutroom.sh start` | start and wait until healthy (up to five minutes); `--build` rebuilds the image first |
| `./opencutroom.sh stop` | stop and remove the container; your data is kept |
| `./opencutroom.sh restart` | stop, then start and wait until healthy |
| `./opencutroom.sh status` | the container and its state |
| `./opencutroom.sh logs` | follow the logs |
| `./opencutroom.sh health` | the app's health and, on PostgreSQL, the database's (exits 1 when either is not well), then what each [suite service](../integrations/suite.md#what-works-now) can do |
| `./opencutroom.sh engine-models` | our own audio engine's models: list, or install after asking, from [models you already have](../integrations/suite.md#models-you-already-have) where it can ([suite integrations](../integrations/suite.md#our-own-engine)) |
| `./opencutroom.sh build` | build the image from the checkout; takes `docker compose build` options such as `--no-cache` |
| `./opencutroom.sh update` | rebuild with newer base images (or pull the release's image with `docker-compose.prod.yml`), then start |
| `./opencutroom.sh push` | for publishing a release: build the image from the checkout, check what it holds, scan it with Trivy (which must be installed) and push `:<version>` and `:latest` to Docker Hub. `--no-push` stops after the scan, `--version=X.Y.Z` overrides `VERSION`, `--no-latest` leaves `:latest` where it is, `CUTROOM_REPOSITORY` the Docker Hub user |
| `./opencutroom.sh backup` | stop, write the data folder, with a dump of a PostgreSQL database, to `backups/opencutroom_<time>.tar.gz` and `.env` beside it, start again |
| `./opencutroom.sh restore FILE` | check that FILE is a whole backup of this kind of install, ask, replace the data folder's contents and the database with it, then start. A restore that fails leaves the data and the app as they were; it needs free space for the backup's contents beside the present data |
| `./opencutroom.sh database move` | move an install on SQLite to PostgreSQL ([the database](database.md#move-from-sqlite-to-postgresql)) |
| `./opencutroom.sh database undo-move` | after asking, go back to the SQLite files of before the move; later settings, jobs and takes are lost |
| `./opencutroom.sh shell` | a shell in the app container |
| `./opencutroom.sh clean` | remove this instance's stopped containers and dangling images |
| `./opencutroom.sh purge` | after asking, remove this instance's containers; the data folder and the database volume are kept |
| `./opencutroom.sh help` | list the commands |

`up` and `down` are the old names of `start` and `stop` and still work.

A question (in `restore`, `purge` and `database undo-move`) is answered **no** when nobody can answer, for example in a script. Set `ASSUME_YES=true` to answer yes.

## Health

The app is healthy when the editing engine is ready; `GET /healthz` answers 200 then and 503 before. After a start allow about a minute and a half. `./opencutroom.sh health` reads the container's health check, which calls that route. The route says that the app answers, not that its database does, so on PostgreSQL `health` also asks the database: `pg_isready` for our own server, a query for the suite's. A database that does not answer is reported as unreachable.
