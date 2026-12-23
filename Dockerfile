# syntax=docker/dockerfile:1
# OpenCutRoom: cutroom (Rust) on :5673 serving the Svelte page and proxying Scarlet's engine, built from source at the
# pinned tag (engine/scarlet.pin). Run engine/prepare.sh first: it fetches the pinned source into engine/.scarlet.
# Base images are pinned by digest in phase 1's supply-chain step (standard 08).

FROM node:24-trixie-slim AS engine
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates python3 build-essential git \
  && rm -rf /var/lib/apt/lists/* && npm install -g pnpm@12.16.1
WORKDIR /app/engine/.scarlet
COPY engine/.scarlet ./
RUN --mount=type=cache,id=ocr-pnpm,target=/pnpm-store pnpm install --frozen-lockfile --store-dir /pnpm-store \
  && pnpm --filter '@scarlet/server...' --filter '@scarlet/agent...' --filter '@scarlet/mcp...' build

FROM engine AS mcp
WORKDIR /app/cutroom-mcp
COPY cutroom-mcp/package.json cutroom-mcp/package-lock.json* cutroom-mcp/tsconfig.json ./
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm npm install --no-audit --no-fund
COPY cutroom-mcp/src ./src
RUN npm run build

FROM engine AS frontend
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json* ./
RUN --mount=type=cache,id=ocr-npm,target=/root/.npm npm install --no-audit --no-fund
COPY frontend ./
RUN npm run build

FROM rust:1-slim-trixie AS rust
WORKDIR /src
COPY Cargo.toml Cargo.lock* clippy.toml rustfmt.toml ./
COPY crates crates
RUN --mount=type=cache,id=ocr-cargo-reg,target=/usr/local/cargo/registry \
    --mount=type=cache,id=ocr-cargo-target,target=/src/target \
    cargo build --release -p cutroom-server && cp target/release/cutroom /cutroom

FROM node:24-trixie-slim AS runtime
# ffmpeg for renders (NVENC when the GPU overlay is on); Chrome's libraries for captions and graphics;
# bubblewrap and socat for the assistant's sandbox; Claude Code for the assistant host.
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg ca-certificates tini git bubblewrap socat \
    fonts-liberation libnss3 libnspr4 libgbm1 libasound2t64 libatk-bridge2.0-0t64 libatk1.0-0t64 libdbus-1-3 \
    libxkbcommon0 libxcomposite1 libxdamage1 libxfixes3 libxrandr2 \
  && rm -rf /var/lib/apt/lists/* \
  && npm install -g @anthropic-ai/claude-code@2.1.356 \
  && mkdir -p /data && chown node:node /data
COPY --from=engine /app/engine/.scarlet /app/engine/.scarlet
COPY --from=mcp /app/cutroom-mcp /app/cutroom-mcp
COPY --from=frontend /app/frontend/build /app/static
COPY --from=rust /cutroom /usr/local/bin/cutroom
COPY skills /app/skills
USER 1000
ENV CUTROOM_BIND=0.0.0.0:5673 CUTROOM_DATA=/data CUTROOM_STATIC=/app/static CUTROOM_SCARLET=/app/engine/.scarlet \
    CUTROOM_MCP=/app/cutroom-mcp/dist/index.js CUTROOM_SKILLS=/app/skills \
    SCARLET_SAMPLE_DIR=/app/engine/.scarlet/samples/first-project SCARLET_TELEMETRY_ENABLED=false \
    SCARLET_HOME=/data/agent CLAUDE_CONFIG_DIR=/data/claude
EXPOSE 5673
HEALTHCHECK --interval=15s --timeout=5s --start-period=90s \
  CMD ["node", "-e", "fetch('http://127.0.0.1:5673/healthz').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"]
ENTRYPOINT ["tini", "--", "cutroom"]
CMD ["serve"]
