#!/bin/bash
# `docker compose config` for every overlay on top of the main file, and for the sets setup writes together.
# Placeholder values only: .env is never read, and nothing is started.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

export CUTROOM_PASSWORD=placeholder-only CUTROOM_DATA_DIR=/placeholder CUTROOM_MEDIA_DIR=/placeholder \
    CUTROOM_AUDIO_SHARE_HOST_DIR=/placeholder CUTROOM_AUDIO_ENGINE_SHARE_DIR=/placeholder \
    CUTROOM_OPENWEBUI_NETWORK=placeholder CUTROOM_PUBLIC_URL=https://placeholder.invalid \
    CUTROOM_GATE_SECRET_HOST_FILE=/placeholder CLAUDE_CODE_HOST_BIN=/placeholder \
    CUTROOM_OPENPROCESSOR_NETWORK=placeholder CUTROOM_OPENSPEAKERS_NETWORK=placeholder ENGINE_IMAGE=placeholder:local \
    CUTROOM_ENGINE_MODELS_DIR=/placeholder CUTROOM_ENGINE_GPU=0
unset ANTHROPIC_API_KEY

failed=0

# resolves NAME...: the main file with docker-compose.NAME.yml for each name, in that order.
resolves() {
    local files=(-f docker-compose.yml) name
    for name in "$@"; do
        files+=(-f "docker-compose.$name.yml")
    done
    if ! docker compose --env-file /dev/null "${files[@]}" config -q; then
        echo "FAIL compose: $*" >&2
        failed=1
    fi
}

for file in docker-compose.*.yml; do
    name="${file#docker-compose.}"
    name="${name%.yml}"
    # engine-gpu and suite-db only change a service that another of these files defines, so they have no meaning alone.
    [[ "$name" == *.example || "$name" == engine-gpu || "$name" == suite-db ]] || resolves "$name"
done
resolves postgres suite-db
resolves postgres suite-db gate
resolves suite audio
resolves openprocessor engine-shared audio
resolves openprocessor suite
resolves openprocessor openspeakers engine-shared audio
resolves audio engine
resolves prod postgres openprocessor audio engine engine-gpu gate
exit "$failed"
