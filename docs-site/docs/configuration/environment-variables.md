# Environment variables

The web app reads these from `.env`. Start from `.env.example`. Values the **Settings** page also offers (addresses, keys, the local model) are only first values: what you save there wins.

## Required

| Variable | What it is |
| --- | --- |
| `CUTROOM_PASSWORD` | sign-in password, at least 12 characters |
| `CUTROOM_DATA_DIR` | writable data folder on the host, owned or writable by user 1000 |
| `CUTROOM_MEDIA_DIR` | footage folder on the host, mounted read-only |

## Server

| Variable | Default | What it is |
| --- | --- | --- |
| `CUTROOM_BIND_ADDR` | `127.0.0.1` | host address the port 5673 listens on |
| `COMPOSE_PROJECT_NAME` | `opencutroom` | names the containers; use another for a second instance |
| `CUTROOM_GPU` | `0` | GPU used by `docker-compose.gpu.yml` |
| `RUST_LOG` | `info` | log level |

## Local model

| Variable | What it is |
| --- | --- |
| `CUTROOM_LOCAL_MODEL_URL` | a server with an Anthropic-style API |
| `CUTROOM_LOCAL_MODEL_INPUTS` | what it takes: `text`, or `text,image` |

## Suite services

These reach the app when `docker-compose.suite.yml` is in use.

| Variable | What it is |
| --- | --- |
| `CUTROOM_SUITE_NETWORK` | existing Docker network to join, default `open-suite` |
| `CUTROOM_OPENPROCESSOR_URL`, `CUTROOM_OPENPROCESSOR_KEY` | the library |
| `CUTROOM_HEARTH_URL`, `CUTROOM_HEARTH_KEY` | generation |
| `CUTROOM_TRANSCRIBE_URL`, `CUTROOM_TRANSCRIBE_KEY` | transcription |
