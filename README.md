# OpenCutRoom

A self-hosted, AI-first video editor. Describe an edit in chat or with a skill, review each change against the
original, generate shots with a local model, and export to an MP4, captions, or a Final Cut handoff. Finished films
go into the OpenProcessor library.

It is a Svelte 5 frontend over [Scarlet](https://github.com/Forward-Future/scarlet)'s editing engine (MIT, used
unchanged at a pinned tag), with a small Rust service for login, the engine proxy, suite connectors, generation and
exports. It ships as a Docker web app and a Tauri desktop app from one codebase.

**Status:** in development. See `docs/design/00_plan.md`.

## Run (web)

```bash
cp .env.example .env        # set the password and folders
engine/prepare.sh           # build Scarlet at the pinned tag
docker compose up -d --build
```

Open `http://127.0.0.1:5673`.
