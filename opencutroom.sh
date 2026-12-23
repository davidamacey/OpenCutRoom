#!/bin/bash
# OpenCutRoom management. Which compose files are used comes from COMPOSE_FILE in .env (see .env.example). The command
# names are the sibling apps' (openaudio.sh, openspeakers.sh) for the same actions.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")"
# shellcheck source=scripts/common.sh
source scripts/common.sh

# The image's tag (docker-compose.yml), for the build and for every later command that names the image.
VERSION="$(cat VERSION)"
export VERSION

SERVICE=app
# Left out of a backup: scratch that Scarlet and Chrome remake, and caches under HOME.
BACKUP_EXCLUDES=(--exclude=./tmp --exclude=./home/.cache)

usage() {
    cat << 'END'
Usage: ./opencutroom.sh COMMAND

  start [--build]   Start the app and wait until it is healthy
  stop              Stop the app (your data is kept)
  restart           Stop, then start and wait until healthy
  status            Container list
  logs [service]    Follow the logs
  health            The app's health; exit 1 when it is not healthy
  build [options]   Build the image from this checkout (docker compose build options)
  update            Pull the published image, or rebuild from this checkout, and restart
  push [options]    Build the image, check and scan it, push it to Docker Hub (scripts/build-push.sh --help)
  backup            Stop, write backups/opencutroom_<time>.tar.gz of the data folder and a copy of .env, start again
  restore FILE      Replace the data folder's contents with a backup, then start
  shell             A shell in the app container
  clean             Remove this instance's stopped containers and dangling images
  purge             Remove this instance's containers (the data folder on the host is kept)
  help              This text

  up, down          Old names of start and stop

First run: ./setup-opencutroom.sh writes .env. The instance is COMPOSE_PROJECT_NAME in .env (default: opencutroom).
END
}

require_env() {
    require_docker
    [[ -f .env ]] || die "no .env here; run ./setup-opencutroom.sh first"
}

access_info() {
    local bind port
    bind="$(get_env_value CUTROOM_BIND_ADDR)"
    bind="${bind:-127.0.0.1}"
    # Compose's order, so this names the port it published: the shell's setting, then .env's.
    port="${CUTROOM_PORT-$(get_env_value CUTROOM_PORT)}"
    port="${port:-5673}"
    # The gate overlay binds the port to this computer, whatever CUTROOM_BIND_ADDR says.
    [[ "${COMPOSE_FILE:-$(get_env_value COMPOSE_FILE)}" != *docker-compose.gate.yml* ]] || bind=127.0.0.1
    if [[ "$bind" == 127.0.0.1 ]]; then
        log_info "OpenCutRoom: http://127.0.0.1:$port (this computer only; CUTROOM_BIND_ADDR in .env)"
    else
        log_info "OpenCutRoom: port $port on $bind"
    fi
}

start() {
    require_env
    local args=(up -d --wait --wait-timeout 300)
    case "${1:-}" in
        "") ;;
        --build) args+=(--build) ;;
        *) die "unknown option for start: $1 (the mode is COMPOSE_FILE in .env)" ;;
    esac
    docker compose "${args[@]}"
    access_info
}

stop() {
    require_env
    docker compose down
}

# app_state: "<state> <health>" of the app container, empty when it does not exist.
app_state() {
    docker compose ps --all --format '{{.Service}} {{.State}} {{.Health}}' \
        | awk -v s="$SERVICE" '$1 == s { print $2, $3 }'
}

health() {
    require_env
    local line
    line="$(app_state)"
    if [[ "$line" == "running healthy" ]]; then
        log_success "$SERVICE: healthy"
        return 0
    fi
    log_error "$SERVICE: ${line:-not created}"
    return 1
}

update() {
    require_env
    if uses_published_images; then
        # VERSION names one release, the one of this checkout: this fetches its image again.
        log_info "Image of release $VERSION (the VERSION file). For a newer release, check out its tag first."
        docker compose pull
    else
        # Built from this checkout: pulling would replace the build.
        docker compose build --pull
    fi
    start
}

# data_dir: CUTROOM_DATA_DIR from .env, which must name an existing folder.
data_dir() {
    local dir
    dir="${CUTROOM_DATA_DIR:-$(get_env_value CUTROOM_DATA_DIR)}"
    [[ -n "$dir" && -d "$dir" ]] || die "CUTROOM_DATA_DIR in .env is not a folder: ${dir:-unset}"
    printf '%s\n' "$dir"
}

# in_container ARGS...: a one-off container of the image with the data folder at /data, so the files are read and
# written as user 1000 whatever the host user is. The app itself is stopped meanwhile, so SQLite is at rest.
in_container() {
    docker compose run --rm --no-deps -T --entrypoint "$1" "$SERVICE" "${@:2}"
}

backup() {
    require_env
    data_dir > /dev/null
    local was_running=false file
    [[ "$(app_state)" != running* ]] || was_running=true
    mkdir -p backups
    chmod 700 backups
    file="backups/opencutroom_$(date +%Y%m%d_%H%M%S)"
    docker compose stop "$SERVICE"
    if ! in_container tar -C /data "${BACKUP_EXCLUDES[@]}" -czf - . > "$file.tar.gz.part"; then
        rm -f "$file.tar.gz.part"
        [[ "$was_running" != true ]] || start
        die "the backup failed; nothing was written"
    fi
    mv "$file.tar.gz.part" "$file.tar.gz"
    (
        umask 077
        cp .env "$file.env"
    )
    log_success "Backup written to $file.tar.gz, with .env as $file.env (it holds the password: keep both private)"
    [[ "$was_running" != true ]] || start
}

restore() {
    require_env
    local file="${1:-}" dir
    [[ -f "$file" ]] || die "usage: ./opencutroom.sh restore FILE (a .tar.gz made by backup)"
    dir="$(data_dir)"
    confirm "Replace everything in $dir with $file?" || die "cancelled"
    docker compose stop "$SERVICE"
    in_container sh -c 'find /data -mindepth 1 -delete && tar -C /data -xzf -' < "$file"
    log_success "Data folder restored from $file"
    start
}

clean() {
    require_docker
    local filter
    filter="label=com.docker.compose.project=$(project_name)"
    docker container prune -f --filter "$filter"
    docker image prune -f --filter "$filter"
}

purge() {
    require_env
    confirm "Remove the containers of $(project_name)? The data folder on the host is kept." || die "cancelled"
    docker compose down --remove-orphans
    log_info "Delete CUTROOM_DATA_DIR yourself if you no longer want the projects and films in it."
}

main() {
    local command="${1:-help}"
    [[ $# -eq 0 ]] || shift
    case "$command" in
        start | up) start "$@" ;;
        stop | down) stop ;;
        restart)
            stop
            start
            ;;
        status)
            require_env
            docker compose ps
            ;;
        logs)
            require_env
            docker compose logs -f --tail 200 "$@"
            ;;
        health) health ;;
        build)
            require_env
            docker compose build "$@"
            ;;
        update) update ;;
        push) exec scripts/build-push.sh "$@" ;;
        backup) backup ;;
        restore) restore "$@" ;;
        shell)
            require_env
            docker compose exec "$SERVICE" bash
            ;;
        clean) clean ;;
        purge) purge ;;
        help | --help | -h) usage ;;
        *)
            log_error "unknown command: $command"
            usage >&2
            exit 1
            ;;
    esac
}

main "$@"
