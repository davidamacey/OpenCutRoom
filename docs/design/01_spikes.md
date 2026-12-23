# OpenCutRoom: phase 0 spike results

Phase 0 of [`00_plan.md`](00_plan.md) §7. Spike code is thrown away. It lived in `.claude/tmp/spikes/` (not committed),
and this file keeps what it taught.

| # | State | Date |
| --- | --- | --- |
| G1, G2 | deferred by the owner (build first) | 2026-12-22 |
| S1 | passed | 2026-12-22 |
| S7 | passed | 2026-12-22 |
| S2–S6 | not started | |

## Pin

- Scarlet **v0.1.1538**, commit `5f61e496d` (2026-12-21). The owner's `feat/web-host` branch is built on this tag.
- The source goes into the build as `git archive v0.1.1538`, so the Scarlet checkout is never changed.

## S1: engine from source, run by Rust, a cut playing in a Svelte page

### Shape tried

- Dockerfile stage `engine`: `node:24-trixie-slim`, pnpm 12.16.1, `pnpm install --frozen-lockfile`,
  `pnpm --filter '@scarlet/server...' build`. The same commands as Scarlet's `docs/headless.md` and the webhost.
- `cutroom` (axum) is one library with `serve(config, listener, shutdown)` and a thin `main`:
  - **Supervisor:** starts `node apps/server/dist/cli.js serve --solo --port <free loopback> --data <dir>`, reads the
    `SCARLET_READY {port, token, editorToken, version}` line (never logged), and restarts with backoff (1 s to 30 s,
    reset after 60 s up). It stops the engine with SIGTERM, then SIGKILL after 10 s. This follows Scarlet's desktop
    host (`apps/desktop/src-tauri/src/engine/mod.rs`).
  - **`/engine/*` proxy:** strips `/engine` and adds `Authorization: Bearer <editorToken>`. It drops Origin, Cookie,
    Host and hop-by-hop headers, and refuses a foreign Origin (the webhost's nginx rules). Bodies stream both ways;
    the read timeout is 10 min, because render requests with `wait=1` hold the connection.
  - Static page with an `index.html` fallback; `/healthz` is 503 until the engine is ready.
- Page: plain Vite and Svelte 5. It depends on the engine stage's **built** `@scarlet/shared` and `@scarlet/timeline`
  (`file:` links; both export `dist/`).
  - `ScarletClient({ baseUrl: origin + "/engine" })` with no token. The client builds `${baseUrl}/api${path}`, so the
    proxy only strips the prefix.
  - Player: Scarlet's `cutStream.ts`, `videoRequests.ts` and `playbackFragments.ts`, copied unchanged with an MIT
    header. Two small stand-ins replace `client.ts` (which pulls in the mock client and desktop bridge) and
    `playbackLog.ts` (which needs the desktop log). The page wiring copies `GridPreviewPlayback.ts`:
    `openCutStream(video, planPlaybackSegments(project, timeline), 0, playbackLoader(...), fail)`.
  - The cut is Scarlet's sample project (`POST /api/projects/sample`, with `SCARLET_SAMPLE_DIR` set).

### Result

**Passed, 2026-12-22.** In Chromium (Playwright's build, headed on the desktop session), the Scarlet sample cut played
through cutroom's proxy with Scarlet's own stream player.

- `MediaSource.isTypeSupported('video/mp4; codecs="avc1.640028,fLaC"')` is true.
- The sample has 9 sections and runs 31.5 s; the clock passed 5.9 s.
- Sections render on demand: the first took 4.6 s, later ones 1.7–2.3 s each, on a host at load average ~115 (48
  cores), CPU encode (no GPU in the spike container).
- `/healthz` reports the engine version (0.1.4). A request with a foreign `Origin` gets 403.
- The image builds from source at the pin. Apt installs took most of the ~25 min on the loaded host; pnpm install and
  the TypeScript builds were a few minutes.

**Found:**

1. **tokio's `Child::wait()` closes the child's stdin**, and `serve --solo` stops when stdin closes (C4 in
   `02_build_plan.md`). The first run restarted the engine in a loop ("shutting down via=stdin"). The fix is to take
   stdin out of the `Child` and hold it for the run. Dropping it is then the first graceful stop signal.
2. The page's `file:` links to the engine tree's built `@scarlet/shared` and `@scarlet/timeline` work; Vite
   bundles them, along with their patched zod.

## S7: Tauri 2 window on Linux

### Shape tried

- Tauri 2 app. `cutroom_spike::serve` runs **in-process** on `127.0.0.1:<random>`; the window opens
  `http://127.0.0.1:<port>/?access=<random token>`. The token becomes an HttpOnly cookie, and requests without it get
  401, so other local users can't reach the engine.
- Engine sidecar: Scarlet's own `apps/server/scripts/build-sea.mjs` (a Node single executable), built in the same
  Dockerfile (`--target sea-out`). It is listed in `externalBin`, so Tauri places it beside the program.
- ffmpeg comes from the system, as Scarlet's Linux `.deb` does (`tauri.linux.conf.json` depends on `ffmpeg`).

### Result

**Passed, 2026-12-22.** The same scratch page played the sample cut in a Tauri 2 window (WebKitGTK 2.52 on Linux), to
24 s of 31.5 s, through `cutroom_spike::serve` running in the app's process.

- **Sidecar:** Scarlet's `build-sea.mjs` single-file engine, 141 MB, built inside the same `node:24` container as the
  web engine (`engine/prepare.sh --sea`). Tauri copies it beside the program from `externalBin`.
  - It uses the host's ffmpeg (9.1, NVENC found).
  - It exits with the app: `kill_on_drop` plus the stdin rule, so nothing was left running.
- **Access:** a random token in the first URL becomes an HttpOnly cookie, and the page's engine calls then succeed.
- **Data:** the desktop library goes to `~/.local/share/<identifier>/`, which is on the root disk on the Linux build host.
  That's fine for a laptop, but note it.
- **Build:** the debug build compiled about 400 crates in ~10 min on the loaded host, with sccache and mold.
- `getrandom` 0.3 needs its `std` feature for `?` into `Box<dyn Error>`.

## Open items for phase 1 and 2

- Base images pinned by digest, and the Trivy gate (standard 08, 11). The spike used tags.
- The WebSocket proxy (`/engine/ws`) is not exercised by playback. Build and test it with the chat and review lanes.
