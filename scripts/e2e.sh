#!/usr/bin/env bash
# Start a throwaway OpenCutRoom stack, run the Playwright suite against it, keep the report and remove the stack.
# See docs-site/docs/developer-guide/development.md. Arguments go to `playwright test`.
#
# The stack gets its own password, data folder and media folder (frontend/e2e/fixtures) under .claude/tmp/e2e/, and
# reads no .env. E2E_ASSISTANT=1 and E2E_HEARTH=1 add the model key or Hearth from an env file (E2E_ENV_FILE,
# default .env), which Docker Compose reads; this script never does.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$root/.claude/tmp/e2e"
artifacts="$root/frontend/e2e/.artifacts"
port="${E2E_PORT:-5673}"
assistant="${E2E_ASSISTANT:-0}"
hearth="${E2E_HEARTH:-0}"
compose=()

die() {
    echo "e2e: $*" >&2
    exit 1
}

check_host() {
    command -v docker > /dev/null || die "docker is not installed"
    docker compose version > /dev/null 2>&1 || die "the docker compose plugin is not installed"
    [[ -x "$root/frontend/node_modules/.bin/playwright" ]] || die "run npm install in frontend/ first"
    # The container runs as user 1000 and has to write the data folder made here.
    [[ "$(id -u)" == 1000 ]] || die "run this as user 1000, the container's user"
    if (exec 3<> "/dev/tcp/127.0.0.1/$port") 2> /dev/null; then
        die "port $port is in use; set E2E_PORT to a free one"
    fi
}

# What Compose would otherwise take from the calling shell in place of the files written below. The suite network
# stays: it names a Docker network of this host, for E2E_HEARTH=1.
clear_shell_settings() {
    local name
    for name in $(compgen -e); do
        case "$name" in
            CUTROOM_SUITE_NETWORK) ;;
            CUTROOM_* | COMPOSE_* | VERSION) unset "$name" ;;
        esac
    done
}

write_env() {
    local password="$1" version="$2"
    cat > "$work/stack.env" << END
COMPOSE_PROJECT_NAME=opencutroom-e2e
VERSION=$version
CUTROOM_PASSWORD=$password
CUTROOM_DATA_DIR=$work/data
CUTROOM_MEDIA_DIR=$work/media
CUTROOM_BIND_ADDR=127.0.0.1
CUTROOM_PUBLIC_URL=
CUTROOM_AGENT=
CUTROOM_LOCAL_MODEL_URL=
CUTROOM_OPENPROCESSOR_URL=
CUTROOM_OPENPROCESSOR_KEY=
CUTROOM_OP_PROJECT=
CUTROOM_OP_FILMS_DIR=
CUTROOM_TRANSCRIBE_URL=
CUTROOM_TRANSCRIBE_KEY=
CUTROOM_OPENSPEAKERS_URL=
CUTROOM_OPENSPEAKERS_KEY=
CUTROOM_AUDIO_GRPC_URL=
END
    # The port, and no secret-file setting from an overlay's env file: cutroom would read it in place of the above.
    cat > "$work/override.yml" << END
services:
  app:
    restart: "no"
    ports: !override ["127.0.0.1:$port:5673"]
    environment:
      CUTROOM_PASSWORD_FILE: !reset null
      CUTROOM_OPENPROCESSOR_KEY_FILE: !reset null
      CUTROOM_TRANSCRIBE_KEY_FILE: !reset null
      CUTROOM_OPENSPEAKERS_KEY_FILE: !reset null
END
}

compose_command() {
    compose=(docker compose --project-directory "$root")
    local files=(-f "$root/docker-compose.yml")
    if [[ "$assistant" == 1 || "$hearth" == 1 ]]; then
        local overlay_env="${E2E_ENV_FILE:-$root/.env}"
        [[ -f "$overlay_env" ]] || die "no $overlay_env for the model key or Hearth; set E2E_ENV_FILE"
        compose+=(--env-file "$overlay_env")
        [[ "$assistant" != 1 ]] || files+=(-f "$root/docker-compose.test.yml")
        [[ "$hearth" != 1 ]] || files+=(-f "$root/docker-compose.suite.yml")
    fi
    # Last, so it wins over the overlay's env file.
    compose+=(--env-file "$work/stack.env" "${files[@]}" -f "$work/override.yml")
}

finish() {
    local status=$?
    trap - EXIT
    "${compose[@]}" logs --no-color > "$work/stack.log" 2>&1 || true
    "${compose[@]}" down --remove-orphans || echo "e2e: the stack did not stop" >&2
    rm -rf "${work:?}/data" "${work:?}/media" "$work/stack.env" "$work/override.yml"
    if [[ -d "$artifacts/report" ]]; then
        rm -rf "${work:?}/report" "${work:?}/results"
        cp -R "$artifacts/report" "$work/report"
        [[ ! -d "$artifacts/results" ]] || cp -R "$artifacts/results" "$work/results"
    fi
    rm -f "$artifacts/auth.json"
    echo "e2e: report in $work/report, stack log in $work/stack.log"
    exit "$status"
}

main() {
    check_host
    clear_shell_settings

    umask 077
    mkdir -p "$work"
    rm -rf "${work:?}/data" "${work:?}/media"
    mkdir "$work/data" "$work/media"
    cp "$root"/frontend/e2e/fixtures/* "$work/media/"
    rm -rf "${artifacts:?}/report" "${artifacts:?}/results"

    local password version up=(up -d --wait --wait-timeout 300)
    password="$(head -c 48 /dev/urandom | base64 | tr -dc 'A-Za-z0-9')"
    if [[ -n "${E2E_IMAGE_VERSION:-}" ]]; then
        version="$E2E_IMAGE_VERSION"
        up+=(--no-build)
    else
        version=e2e
        up+=(--build)
    fi
    write_env "$password" "$version"
    compose_command
    trap finish EXIT
    "${compose[@]}" "${up[@]}"

    [[ "$assistant" == 1 ]] || echo "e2e: assistant specs not run; set E2E_ASSISTANT=1 (a model key)"
    [[ "$hearth" == 1 ]] || echo "e2e: generation specs not run; set E2E_HEARTH=1"
    cd "$root/frontend"
    BASE_URL="http://127.0.0.1:$port" E2E_PASSWORD="$password" E2E_ASSISTANT="$assistant" \
        E2E_HEARTH="$hearth" node_modules/.bin/playwright test "$@"
}

main "$@"
