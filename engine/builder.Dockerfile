# syntax=docker/dockerfile:1
# Builds Scarlet from source at the pinned tag. Used by engine/prepare.sh (host tree) and the app Dockerfile.
FROM node:24-trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates python3 build-essential git \
  && rm -rf /var/lib/apt/lists/* && npm install -g pnpm@12.16.1
