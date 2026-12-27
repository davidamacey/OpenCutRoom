# Update

Make a [backup](backup-restore.md) first.

## A one-line install

Run the newer release's one-liner from the install folder or the one above it (or with `OPENCUTROOM_DIR` set to the install folder). It replaces the compose files and scripts, keeps `.env`, and reports any setting there that the new `.env.example` no longer names:

```bash
curl -fsSL https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v0.1.1/setup-opencutroom.sh | bash
cd opencutroom
./opencutroom.sh update
```

The address names the release: replace its tag with the one you are moving to. `./opencutroom.sh update` pulls the published image of the installed release, also when an image with that tag is already on your computer, and restarts.

## A clone with the published image

With `docker-compose.prod.yml` in `COMPOSE_FILE` (the default for a new `.env`), the image tag is the checkout's `VERSION`:

```bash
git fetch --tags
git checkout v<version>
./setup-opencutroom.sh --env-only
./opencutroom.sh update
```

Running setup again keeps `.env` and reports any setting there that the new `.env.example` no longer names.

## A clone that builds the image

```bash
git pull
./opencutroom.sh update
```

`update` rebuilds the image from the checkout, with newer base images, and starts it. Builds are tagged `<VERSION>-local`; an image you built under the plain tag before this can be removed with `docker image rm davidamacey/opencutroom:<VERSION>`. The editing engine is rebuilt when its pin (`engine/scarlet.pin`) changed. To move to a tagged release instead of the newest commit, check out its tag as above, then run `./opencutroom.sh update`.

## What is kept

Everything OpenCutRoom writes is in `CUTROOM_DATA_DIR`, which an update does not touch. The store in it is upgraded when the new version starts.
