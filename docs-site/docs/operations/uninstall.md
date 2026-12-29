# Uninstall

```bash
./opencutroom.sh purge
docker image rm davidamacey/opencutroom:<version>
```

`purge` asks, then removes this instance's containers. It never deletes the data folder, which is a folder on your machine, or the [database](database.md) volume. The image tag is the `VERSION` file's (`dev` for an image built without `./opencutroom.sh`).

Then, if you no longer want the settings and keys, delete the database volume of a PostgreSQL install:

```bash
docker volume rm opencutroom_pgdata
```

And delete the data folder (`CUTROOM_DATA_DIR`) and `backups/` if you no longer want the projects, films and keys in them, and the clone (with `secrets/` in it).

The desktop app is removed like any other app on your system.
