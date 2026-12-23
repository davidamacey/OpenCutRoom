#!/usr/bin/env bash
# OpenCutRoom management. Which compose files are used comes from COMPOSE_FILE in .env (see the README).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"

# The image's tag (docker-compose.yml), for the build and for every later command that names the image.
VERSION="$(cat VERSION)"
export VERSION

usage() {
    cat << 'END'
Usage: ./opencutroom.sh COMMAND

  up [--build]   Start the app and wait until it is healthy
  down           Stop the app (your data is kept)
  logs [...]     Follow the logs
  status         Container list and health
  update         Rebuild from this checkout with newer base images and restart
  help           This text

Before the first start: cp .env.example .env and set the values.
END
}

die() {
    echo "opencutroom: $*" >&2
    exit 1
}

require_env() {
    command -v docker > /dev/null || die "docker is not installed"
    docker compose version > /dev/null 2>&1 || die "the docker compose plugin is not installed"
    [[ -f .env ]] || die "no .env here; copy .env.example to .env and set the values"
}

up() {
    local args=(up -d --wait --wait-timeout 300)
    case "${1:-}" in
        "") ;;
        --build) args+=(--build) ;;
        *) die "unknown option for up: $1" ;;
    esac
    docker compose "${args[@]}"
    echo "OpenCutRoom is up on port 5673 (http://127.0.0.1:5673 on this computer)."
}

main() {
    local command="${1:-help}"
    [[ $# -eq 0 ]] || shift
    case "$command" in
        up)
            require_env
            up "$@"
            ;;
        down)
            require_env
            docker compose down
            ;;
        logs)
            require_env
            docker compose logs -f --tail 200 "$@"
            ;;
        status)
            require_env
            docker compose ps
            ;;
        update)
            require_env
            docker compose build --pull
            up
            ;;
        help | --help | -h) usage ;;
        *)
            echo "opencutroom: unknown command: $command" >&2
            usage >&2
            exit 1
            ;;
    esac
}

main "$@"
