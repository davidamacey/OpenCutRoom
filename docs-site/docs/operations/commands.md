# Commands

`./opencutroom.sh` wraps `docker compose` for the installation in this folder. It needs `.env`.

| Command | What it does |
| --- | --- |
| `./opencutroom.sh up` | start and wait until healthy; add `--build` to rebuild from the checkout |
| `./opencutroom.sh down` | stop; your data is kept |
| `./opencutroom.sh logs` | follow the logs |
| `./opencutroom.sh status` | list the containers and their health |
| `./opencutroom.sh update` | rebuild with newer base images and restart |
| `./opencutroom.sh help` | list the commands |

Which compose files apply is `COMPOSE_FILE` in `.env`.
