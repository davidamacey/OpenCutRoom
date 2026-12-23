# Backup, update and uninstall

## Backup

Everything OpenCutRoom writes is in `CUTROOM_DATA_DIR`: its database, the projects and their imported media, renders, generated files, films and exports, and the assistant's sign-in and keys. Stop the app, copy that folder and `.env`, and start it again:

```bash
./opencutroom.sh down
cp -a /path/to/appdata/opencutroom /path/to/backup
cp .env /path/to/backup/opencutroom.env
./opencutroom.sh up
```

Keep the backup private: it holds your keys. Footage in the media folder is only read, so back it up with the rest of your library.

## Update

Make a backup first.

```bash
git pull
engine/prepare.sh
./opencutroom.sh update
```

## Uninstall

`./opencutroom.sh down` removes the containers. Then remove the image with `docker image rm`, and delete the data folder if you no longer want the projects and films in it.
