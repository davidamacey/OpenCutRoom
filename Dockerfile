# syntax=docker/dockerfile:1
# OpenCutRoom: cutroom (Rust) on :5673 serving the Svelte page and proxying Scarlet's engine. The engine is built here
# from the pin (engine/scarlet.pin) with engine/patches applied, by engine/prepare.sh: the same script as on a host.
# Base images are pinned by multi-arch index digest; keep the tag so Dependabot can bump both (standard 08).
# Builds for linux/amd64: Chrome for Testing has no arm64 Linux build.

# Go for scarlet-artifacts, the engine's confined file helper (Scarlet's packages/mcp, built by
# apps/desktop/scripts/build-net.mjs). That script would fetch its own pinned Go, whose standard library has HIGH CVEs
# fixed in a later patch release; SCARLET_GO points it at this one. Only the build uses it.
FROM golang:1.27.5-trixie@sha256:9e90ede802d84ae4c908cea5ebd9751386bd5c925d94e51c45b38844341e4e50 AS go

# Node, git, Go and a compiler for Scarlet's native modules. prepare.sh also builds this stage as
# `opencutroom-engine-builder` to build on a host, and the desktop build takes its Node from that image.
FROM node:24.24.0-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6 AS engine-builder
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl git python3 build-essential unzip \
  && rm -rf /var/lib/apt/lists/*
COPY --from=go /usr/local/go /usr/local/go
ENV SCARLET_GO=/usr/local/go/bin/go

# The pinned source with the patches, nothing built. .dockerignore lets only scarlet.pin, prepare.sh and patches/
# through from engine/, so only a pin, script or patch change fetches again.
FROM engine-builder AS engine-source
WORKDIR /app/engine
COPY engine/ ./
RUN ./prepare.sh --fetch

# Scarlet's checksum-pinned Chrome for Testing headless shell for captions and motion graphics, fetched by Scarlet's
# own script at the pin (the version and sha256 live there), as its desktop packages do.
FROM engine-source AS chrome
WORKDIR /app/engine/.scarlet
RUN node apps/desktop/scripts/fetch-chrome.mjs --target x86_64-unknown-linux-gnu

# whisper-cli, what the engine transcribes with while no OpenTranscribe engine is set up: Scarlet's own build at the pin
# (it fetches whisper.cpp at a pinned commit and checks its checksum). CPU programs only, as there is no Vulkan SDK or
# CUDA here: a portable one and one for processors with AVX2, which the engine chooses between. No model is built in; the
# engine downloads one at first use.
FROM engine-source AS whisper
RUN apt-get update && apt-get install -y --no-install-recommends cmake && rm -rf /var/lib/apt/lists/*
WORKDIR /app/engine/.scarlet
RUN node apps/desktop/scripts/build-whisper.mjs \
  && built=apps/desktop/src-tauri/binaries \
  && install -D -m 755 "$built/whisper-cli-x86_64-unknown-linux-gnu" /whisper/whisper-cli \
  && install -D -m 755 "$built/whisper-cpu/whisper-cli" /whisper/whisper-cpu/whisper-cli

FROM engine-source AS engine
RUN --mount=type=cache,id=ocr-pnpm,target=/pnpm-store --mount=type=cache,id=ocr-npm,target=/root/.npm \
    SCARLET_PNPM_STORE=/pnpm-store ./prepare.sh --local

# The built engine with production dependencies only: no vite, vitest, esbuild or TypeScript in the runtime.
FROM engine AS engine-prod
RUN --mount=type=cache,id=ocr-pnpm,target=/pnpm-store --mount=type=cache,id=ocr-npm,target=/root/.npm \
    SCARLET_PNPM_STORE=/pnpm-store ./prepare.sh --prune
# The licences of the npm packages the engine, assistant host and MCP server run with, and the allowlist check.
COPY deny.toml /app/deny.toml
COPY scripts/licenses /app/scripts/licenses
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm \
    for package in apps/server apps/agent packages/mcp; do \
      /app/scripts/licenses/third_party.sh npm ".scarlet/$package" "/licenses/npm-engine-${package##*/}.txt"; \
    done

# What the engine runs, and nothing else: each built package's dist, manifest and production node_modules, in the
# workspace's own layout (the engine finds ../../../skills and ../dist/scarlet-artifacts from its dist folders). A list
# of what goes in, so a new upstream folder or test never ships by default. `pnpm deploy` would move each package out of
# that layout. skills/ is seeded at every start and samples/ is the first-run sample project; the elevenlabs catalog in
# apps/server/build/ is only written by a --sea build, so this one has none.
FROM engine-prod AS engine-runtime
WORKDIR /app/engine/.scarlet
RUN set -eu; mkdir /scarlet-runtime; \
    for package in apps/server apps/agent packages/mcp packages/render packages/shared packages/timeline; do \
      cp -a --parents "$package/package.json" "$package/dist" "$package/node_modules" /scarlet-runtime/; \
    done; \
    cp -a --parents LICENSE package.json node_modules skills samples /scarlet-runtime/

FROM engine AS mcp
WORKDIR /app/cutroom-mcp
COPY cutroom-mcp/package.json cutroom-mcp/package-lock.json cutroom-mcp/tsconfig.json ./
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm npm ci --no-audit --no-fund
COPY cutroom-mcp/src ./src
RUN npm run build && npm prune --omit=dev --no-audit --no-fund
COPY deny.toml /app/deny.toml
COPY scripts/licenses /app/scripts/licenses
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm \
    /app/scripts/licenses/third_party.sh npm . /licenses/npm-cutroom-mcp.txt

FROM engine AS frontend
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm npm ci --no-audit --no-fund
COPY frontend ./
RUN npm run build
# The packages the page bundles, as its build listed them (src/lib/build/bundledPackages.ts).
COPY deny.toml /app/deny.toml
COPY scripts/licenses /app/scripts/licenses
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm \
    /app/scripts/licenses/third_party.sh npm . /licenses/npm-page.txt .svelte-kit/bundled-packages.txt

# cargo-about, built once in its own stage so a source change does not build it again. Only the build uses it.
FROM rust:1.100.1-slim-trixie@sha256:ad7ede69a91f2774ba938f9beeb7971568f056854f269b7be7b27cfb4d72062e AS cargo-about
RUN --mount=type=cache,id=ocr-cargo-reg,target=/usr/local/cargo/registry \
    cargo install cargo-about --version 0.9.3 --locked --features cli --root /opt/cargo-about

FROM rust:1.100.1-slim-trixie@sha256:ad7ede69a91f2774ba938f9beeb7971568f056854f269b7be7b27cfb4d72062e AS rust
WORKDIR /src
COPY Cargo.toml Cargo.lock clippy.toml rustfmt.toml deny.toml ./
COPY crates crates
COPY scripts/licenses scripts/licenses
# The feature `postgres` lets the app keep its own data in PostgreSQL (docker-compose.postgres.yml).
# cargo-about lists the crates compiled in, with their licence texts, and refuses one deny.toml does not allow. It is
# given the same features, or the crates a feature adds are missing from the list.
RUN --mount=type=cache,id=ocr-cargo-reg,target=/usr/local/cargo/registry \
    --mount=type=cache,id=ocr-cargo-target,target=/src/target \
    cargo build --release --locked -p cutroom-server --features cutroom-server/postgres && cp target/release/cutroom /cutroom
COPY --from=cargo-about /opt/cargo-about/bin/cargo-about /usr/local/bin/cargo-about
RUN --mount=type=cache,id=ocr-cargo-reg,target=/usr/local/cargo/registry \
    scripts/licenses/third_party.sh rust Cargo.toml /licenses/rust-crates.txt --features cutroom-server/postgres \
      x86_64-unknown-linux-gnu

# /app/licenses: the licence, NOTICE and every third-party licence of what the image ships, served at /licenses.
FROM engine-builder AS licenses
WORKDIR /app/licenses
COPY LICENSE NOTICE ./
COPY --from=rust /licenses/ ./
COPY --from=engine-prod /licenses/ ./
COPY --from=mcp /licenses/ ./
COPY --from=frontend /licenses/ ./
COPY --from=chrome /app/engine/.scarlet/apps/desktop/src-tauri/binaries/chrome-headless-shell/LICENSE.headless_shell \
     chrome-headless-shell.txt
# Scarlet's notices for the speech, filler and text-reading runtimes and models its engine uses.
COPY --from=engine-source /app/engine/.scarlet/apps/desktop/src-tauri/licenses/ scarlet-runtime/
# The libraries built into whisper-cli.
COPY --from=engine-source /app/engine/.scarlet/apps/desktop/scripts/runtime-notice-sources/whisper-audio-dependencies.txt \
     scarlet-runtime/
# scarlet-artifacts, the assistant's file helper, is a Go program built from the Go standard library alone.
COPY --from=go /usr/local/go/LICENSE go.txt
COPY scripts/licenses/third_party.sh /app/scripts/licenses/third_party.sh
# Where the page says the source is (AGPL-3.0 §13); a changed image built for others must name its own.
ARG OPENCUTROOM_SOURCE_URL=https://github.com/davidamacey/OpenCutRoom
# The runtime stage is the same Node image, so this is the Node it runs.
RUN /app/scripts/licenses/third_party.sh node "$(command -v node)" node.txt \
    && /app/scripts/licenses/third_party.sh index .

FROM node:24.24.0-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6 AS runtime
# ffmpeg and ffprobe for renders and probes (NVENC when the GPU overlay is on); Chrome's libraries for captions and
# graphics (what chrome-headless-shell links, its deb.deps); bubblewrap and socat for the assistant's sandbox
# (docker-compose.sandbox.yml); tini for the entrypoint; ca-certificates for HTTPS. Nothing at runtime runs git.
# upgrade takes Debian's security fixes released since the base image was built.
# Claude Code is not in the published image (its licence may not allow it; scripts/release/check_image_contents.sh
# refuses an image that holds it). A build for your own computer can add it: CLAUDE_CODE_VERSION (a version such as
# 2.1.356, or latest) installs that release from npm. Either way npm, npx, corepack and yarn go: nothing at runtime
# installs packages, and npm's bundled dependencies would ship with them.
ARG CLAUDE_CODE_VERSION=
RUN apt-get update && apt-get upgrade -y --no-install-recommends \
  && apt-get install -y --no-install-recommends ffmpeg ca-certificates tini bubblewrap socat \
    fonts-liberation libnss3 libnspr4 libgbm1 libasound2t64 libatk-bridge2.0-0t64 libatk1.0-0t64 libdbus-1-3 \
    libxkbcommon0 libxcomposite1 libxdamage1 libxfixes3 libxrandr2 \
  && rm -rf /var/lib/apt/lists/* \
  && if [ -n "$CLAUDE_CODE_VERSION" ]; then npm install -g "@anthropic-ai/claude-code@$CLAUDE_CODE_VERSION"; fi \
  && rm -rf /root/.npm /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/corepack /opt/yarn-v* \
    /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack /usr/local/bin/yarn /usr/local/bin/yarnpkg \
  && mkdir -p /data && chown node:node /data
COPY --from=chrome /app/engine/.scarlet/apps/desktop/src-tauri/binaries/chrome-headless-shell /opt/chrome-headless-shell
COPY --from=whisper /whisper /opt/whisper
COPY --from=engine-runtime /scarlet-runtime /app/engine/.scarlet
COPY --from=mcp /app/cutroom-mcp/package.json /app/cutroom-mcp/package.json
COPY --from=mcp /app/cutroom-mcp/dist /app/cutroom-mcp/dist
COPY --from=mcp /app/cutroom-mcp/node_modules /app/cutroom-mcp/node_modules
COPY --from=frontend /app/frontend/build /app/static
COPY --from=rust /cutroom /usr/local/bin/cutroom
COPY skills /app/skills
COPY --from=licenses /app/licenses /app/licenses
COPY docker/entrypoint.sh /usr/local/bin/cutroom-entrypoint
# What the assistant's Claude Code may not read, also one mounted from the host (docker/README.md).
COPY docker/claude-managed-settings.json /etc/claude-code/managed-settings.json
USER 1000
# Everything that grows lives under /data: HOME (an agent program's ~/.cache and ~/.local, yt-dlp), TMPDIR (Scarlet's render
# scratch and Chrome profiles; Scarlet sweeps its own leftovers there at start) and Scarlet's device-transfer videos.
# The entrypoint makes these folders. Claude Code's telemetry, error reports and self-update are off, as on the desktop.
# Node's four default threads make a playing video queue behind other file reads (Scarlet's desktop uses 16).
ENV CUTROOM_BIND=0.0.0.0:5673 CUTROOM_DATA=/data CUTROOM_STATIC=/app/static CUTROOM_SCARLET=/app/engine/.scarlet \
    CUTROOM_MCP=/app/cutroom-mcp/dist/index.js CUTROOM_SKILLS=/app/skills \
    SCARLET_SAMPLE_DIR=/app/engine/.scarlet/samples/first-project SCARLET_TELEMETRY_ENABLED=false \
    SCARLET_HOME=/data/agent CLAUDE_CONFIG_DIR=/data/claude \
    SCARLET_CHROME=/opt/chrome-headless-shell/chrome-headless-shell \
    SCARLET_BIN_DIR=/opt/whisper \
    HOME=/data/home TMPDIR=/data/tmp SCARLET_VIDEO_DIR=/data/videos \
    DISABLE_TELEMETRY=1 DISABLE_ERROR_REPORTING=1 DISABLE_AUTOUPDATER=1 UV_THREADPOOL_SIZE=16
EXPOSE 5673
# The start period covers the engine's ready timeout (180 s in cutroom-engine's launch.rs).
HEALTHCHECK --interval=15s --timeout=5s --start-period=200s \
  CMD ["node", "-e", "fetch('http://127.0.0.1:5673/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
# tini passes SIGTERM to cutroom alone; cutroom stops the assistant host and the engine in order (stop_grace_period).
ENTRYPOINT ["tini", "--", "cutroom-entrypoint"]
CMD ["cutroom", "serve"]
