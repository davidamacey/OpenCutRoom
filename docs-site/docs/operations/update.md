# Update

Make a [backup](backup-restore.md) first.

## A clone that builds the image

```bash
git pull
./opencutroom.sh update
```

`update` rebuilds the image from the checkout, with newer base images, and starts it. The editing engine is rebuilt when its pin (`engine/scarlet.pin`) changed.

To move to a tagged release instead of the newest commit:

```bash
git fetch --tags
git checkout v<version>
./setup-opencutroom.sh --env-only
./opencutroom.sh update
```

Running setup again keeps `.env` and reports any setting there that the new `.env.example` no longer names.

## Published images

With `docker-compose.prod.yml` in `COMPOSE_FILE` (`./setup-opencutroom.sh --prod`), the image tag is the checkout's `VERSION`. Check out the newer release as above, then `./opencutroom.sh update` pulls its image. No image is published yet.

## What is kept

Everything OpenCutRoom writes is in `CUTROOM_DATA_DIR`, which an update does not touch. The store in it is upgraded when the new version starts.
