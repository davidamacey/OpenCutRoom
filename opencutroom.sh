#!/bin/bash
# OpenCutRoom management. Which compose files are used comes from COMPOSE_FILE in .env (see .env.example). The command
# names are the sibling apps' (openaudio.sh, openspeakers.sh) for the same actions.
set -euo pipefail

# Where the user ran this: a path they give is relative to it.
CALLER_DIR="$PWD"
cd "$(dirname "${BASH_SOURCE[0]}")"
# shellcheck source=scripts/common.sh
source scripts/common.sh
# shellcheck source=scripts/engine-models.sh
source scripts/engine-models.sh

# The image's tag (docker-compose.yml), for the build and for every later command that names the image.
export_image_tag

SERVICE=app
# Left out of a backup: scratch that Scarlet and Chrome remake, caches under HOME, and what an interrupted restore left.
BACKUP_EXCLUDES=(--exclude=./tmp --exclude=./home/.cache '--exclude=./.restore-*')
# The app was running before stop_app and has not been started again.
RESUME_APP=false
# A half-written file, removed on the way out.
PARTIAL_FILE=""

usage() {
    cat << 'END'
Usage: ./opencutroom.sh COMMAND

  start [--build]   Start the app and wait until it is healthy
  stop              Stop the app (your data is kept)
  restart           Stop, then start and wait until healthy
  page              Development: build the page in frontend/, restart, and check that it answers
  status            Container list
  logs [service]    Follow the logs
  health            The app's health (exit 1 when it is not healthy), then what each suite service can do
  engine-models     Our own audio engine's models: --list, or install [SET...] [--yes] [--accept-licence TOKEN]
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

# For the commands that make a container: also what the container mounts must be there.
require_start() {
    require_env
    repair_claude_path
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
    require_start
    # A container that setup has since dropped (our own audio engine, switched off) would keep running, on its card.
    local args=(up -d --wait --wait-timeout 300 --remove-orphans)
    case "${1:-}" in
        "") ;;
        --build) args+=(--build) ;;
        *) die "unknown option for start: $1 (the mode is COMPOSE_FILE in .env)" ;;
    esac
    if ! docker compose "${args[@]}"; then
        # The reason (a password, the data folder) is in the app's log, not in what Compose says.
        log_error "OpenCutRoom did not start. The app's last log lines:"
        docker compose logs --no-color --tail 30 "$SERVICE" >&2 || true
        die "What they mean: https://davidamacey.github.io/OpenCutRoom/docs/operations/troubleshooting"
    fi
    access_info
}

stop() {
    require_env
    docker compose down --remove-orphans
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
        # What the app itself finds, with its settings and keys; a service that is off does not make the app unhealthy.
        docker compose exec -T "$SERVICE" cutroom services || log_warn "Could not check the suite services"
        return 0
    fi
    log_error "$SERVICE: ${line:-not created}"
    return 1
}

# page: the development loop for the Svelte page (docker-compose.override.yml serves frontend/build). The server reads
# the page's inline-script hashes when it starts, so a new build needs a restart, and /healthz answers without a page.
page() {
    require_start
    [[ -f frontend/package.json ]] || die "no frontend/ here; page is for a clone with the development overlay"
    (cd frontend && npm run build) || die "the page did not build"
    stop
    start
    local address code
    address="$(docker compose port "$SERVICE" 5673)" || die "$SERVICE publishes no port"
    code="$(curl -s -m 10 -o /dev/null -w '%{http_code}' "http://$address/")"
    [[ "$code" == 200 ]] || die "the page answered $code; is COMPOSE_FILE the development overlay (--dev)?"
    log_success "page: built and served"
}

update() {
    require_start
    if uses_published_images; then
        # VERSION names one release, the one of this checkout: this fetches its image again.
        log_info "Image of release $VERSION (the VERSION file). For a newer release, check out its tag first."
        # The app's only: an engine of our own uses an image built or loaded here.
        docker compose pull --policy always "$SERVICE"
    else
        # Built from this checkout: pulling would replace the build.
        docker compose build --pull
    fi
    start
}

# stop_app: stop the app for work on the data folder. If it was running, it is started again however this script ends
# (a failed command, Ctrl-C), by resume_app.
stop_app() {
    local state
    state="$(app_state)"
    [[ "$state" != running* ]] || RESUME_APP=true
    trap on_exit EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM
    trap 'exit 129' HUP
    docker compose stop "$SERVICE"
}

resume_app() {
    [[ "$RESUME_APP" == true ]] || return 0
    RESUME_APP=false
    start
}

on_exit() {
    [[ -z "$PARTIAL_FILE" ]] || rm -f "$PARTIAL_FILE"
    resume_app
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

# check_backup_room: ask before a backup that may not fit, so the app is not stopped for one that then fails. The data
# folder is measured uncompressed, in a container, as only user 1000 may read it all.
check_backup_room() {
    local size free
    size="$(in_container du -sk --exclude=/data/tmp --exclude=/data/home/.cache '--exclude=/data/.restore-*' /data \
        2> /dev/null | awk 'END { print $1 }')" || size=""
    free="$(df -Pk backups | awk 'NR == 2 { print $4 }')"
    if [[ ! "$size" =~ ^[0-9]+$ || ! "$free" =~ ^[0-9]+$ ]]; then
        log_warn "Could not measure the data folder or the free space"
        return 0
    fi
    ((free < size)) || return 0
    confirm "Only $((free / 1024)) MB free for backups, and the data folder is $((size / 1024)) MB before compression. \
Go on?" || die "not enough free space for the backup; nothing was changed"
}

backup() {
    require_start
    data_dir > /dev/null
    local file
    mkdir -p backups
    chmod 700 backups
    check_backup_room
    file="backups/opencutroom_$(date +%Y%m%d_%H%M%S)"
    PARTIAL_FILE="$file.tar.gz.part"
    stop_app
    in_container tar -C /data "${BACKUP_EXCLUDES[@]}" -czf - . > "$PARTIAL_FILE" \
        || die "the backup failed; nothing was written"
    mv "$PARTIAL_FILE" "$file.tar.gz"
    (
        umask 077
        cp .env "$file.env"
        # The release that made the backup, for going back to it. A comment, so the file is still an .env.
        [[ -z "$(tail -c 1 "$file.env")" ]] || echo >> "$file.env"
        echo "# OpenCutRoom $(cat VERSION)" >> "$file.env"
    )
    log_success "Backup written to $file.tar.gz, with .env as $file.env (it holds the password: keep both private)"
    resume_app
}

# replace_data DIR: never runs on the host; restore sends its text into the container. The archive on stdin is unpacked
# into a new folder inside DIR (DIR is a mount point, so nothing beside it is on the same disk), then the old and the new
# entries change places by renames, and only then are the old ones deleted. Exit 1: DIR is as it was. Exit 3: the old
# entries could not be put back. .restore-* entries of an earlier interrupted run are left alone.
replace_data() {
    set -euo pipefail
    shopt -s dotglob nullglob
    data="$1" new="" old="" swapping=false
    staged=()

    put_back() {
        local path
        # A new entry that is no longer in $new has been moved into place: take it out again first.
        for path in "${staged[@]}"; do
            [[ -e "$path" || -L "$path" ]] || mv -- "$data/${path##*/}" "$path" || return 1
        done
        for path in "$old"/*; do
            mv -- "$path" "$data/" || return 1
        done
    }
    leave() {
        trap '' INT TERM HUP
        if [[ "$swapping" == true ]] && ! put_back; then
            echo "could not put the previous data back; it is in $old" >&2
            exit 3
        fi
        [[ -z "$new" ]] || rm -rf -- "$new"
        [[ -z "$old" ]] || rmdir -- "$old"
        exit 1
    }
    trap leave EXIT
    trap 'exit 1' INT TERM HUP

    new="$(mktemp -d "$data/.restore-new.XXXXXX")"
    tar -C "$new" -xzf -
    staged=("$new"/*)
    old="$(mktemp -d "$data/.restore-old.XXXXXX")"
    swapping=true
    for path in "$data"/*; do
        [[ "${path##*/}" == .restore-* ]] || mv -- "$path" "$old/"
    done
    for path in "${staged[@]}"; do
        mv -- "$path" "$data/"
    done
    trap '' INT TERM HUP
    trap - EXIT
    rm -rf -- "$new" "$old" || echo "the restore is complete, but $old could not be deleted" >&2
}

restore() {
    require_start
    local file="${1:-}" dir listing status=0
    [[ -z "$file" || "$file" == /* ]] || file="$CALLER_DIR/$file"
    [[ -f "$file" ]] || die "usage: ./opencutroom.sh restore FILE (a .tar.gz made by backup)"
    # The whole archive is read before anything is touched: a cut-off file fails here, like any other wrong file.
    listing="$(tar -tzf "$file")" || die "$file is not a whole .tar.gz; nothing was changed"
    grep -qxF ./cutroom.sqlite <<< "$listing" \
        || die "$file is not a backup of OpenCutRoom (no ./cutroom.sqlite in it); nothing was changed"
    dir="$(data_dir)"
    confirm "Replace everything in $dir with $file?" || die "cancelled"
    stop_app
    in_container bash -c "$(declare -f replace_data); replace_data /data" < "$file" || status=$?
    case "$status" in
        0) ;;
        # 1 is replace_data's, or docker's before it ran anything; 125 to 127 are docker's too.
        1 | 125 | 126 | 127)
            die "the restore failed and the data folder is as it was (it needs free space for the backup's contents)"
            ;;
        *)
            RESUME_APP=false
            die "the restore broke off (exit $status): $dir may be half replaced, so the app stays stopped. Your previous data is in $dir/.restore-old.*"
            ;;
    esac
    log_success "Data folder restored from $file"
    RESUME_APP=false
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
            require_start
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
        engine-models)
            require_env
            engine_models "$@"
            ;;
        page) page ;;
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
