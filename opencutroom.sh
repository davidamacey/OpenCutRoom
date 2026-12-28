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
# shellcheck source=scripts/database.sh
source scripts/database.sh

# The image's tag (docker-compose.yml), for the build and for every later command that names the image.
export_image_tag

SERVICE=app
# Left out of a backup: scratch that Scarlet and Chrome remake, caches under HOME, what an interrupted restore left, and
# the engine's downloaded models (about 1 GB, fetched again when missing; a restore keeps those the install has).
BACKUP_EXCLUDES=(--exclude=./tmp --exclude=./home/.cache '--exclude=./.restore-*' --exclude=./library/models)
# The labels of this script's one-off containers: the command they work for, and the run that started them.
JOB_LABEL=opencutroom.job
RUN_LABEL=opencutroom.run
# The command being run, and whether a signal ended it.
JOB=""
INTERRUPTED=false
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
  health            The app's and its database's health (exit 1 when either is not well), then what each suite service
                    can do
  engine-models     Our own audio engine's models: --list, or install [SET...] [--yes] [--accept-licence TOKEN]
  build [options]   Build the image from this checkout (docker compose build options)
  update            Pull the published image, or rebuild from this checkout, and restart
  push [options]    Build the image, check and scan it, push it to Docker Hub (scripts/build-push.sh --help)
  backup            Stop, write backups/opencutroom_<time>.tar.gz of the data (folder and database) and a copy of
                    .env, start again (without the downloaded models)
  restore FILE      Replace the data with a backup's, then start
  database move     Move an install on SQLite to PostgreSQL: back up, copy, check, start
  database undo-move
                    Go back to the SQLite files of before the move (later settings, jobs and takes are lost)
  shell             A shell in the app container
  clean             Remove this instance's stopped containers and dangling images
  purge             Remove this instance's containers (the data folder and the database volume are kept)
  help              This text

  up, down          Old names of start and stop

First run: ./setup-opencutroom.sh writes .env. The instance is COMPOSE_PROJECT_NAME in .env (default: opencutroom).
END
}

require_env() {
    require_docker
    [[ -f .env ]] || die "no .env here; run ./setup-opencutroom.sh first"
}

# refuse_running_job: a one-off container can outlive its script (a kill, a lost terminal) and go on working on the data
# folder and the database. Nothing else may touch them until it has ended.
refuse_running_job() {
    local running
    running="$(docker ps --filter "label=com.docker.compose.project=$(project_name)" --filter "label=$JOB_LABEL" \
        --format "{{.Names}} ({{.Label \"$JOB_LABEL\"}})" | paste -sd, -)" \
        || die "could not list the containers; nothing was changed"
    [[ -z "$running" ]] || die "an earlier command is still working on this install, in the container $running. Nothing \
was changed. Wait until it has ended, then run this again (docker logs -f <its name> follows it)"
}

# For the commands that make a container: also what the container mounts must be there.
require_start() {
    require_env
    refuse_running_job
    repair_claude_path
    ! uses_postgres || [[ -s "$DB_PASSWORD_FILE" ]] \
        || die "no $DB_PASSWORD_FILE here, the database password: run ./setup-opencutroom.sh"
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
    # `down --remove-orphans` would end a one-off container half way through its work.
    refuse_running_job
    docker compose down --remove-orphans
}

# service_state NAME: "<state> <health>" of its container, empty when it does not exist.
service_state() {
    docker compose ps --all --format '{{.Service}} {{.State}} {{.Health}}' \
        | awk -v s="$1" '$1 == s { print $2, $3 }'
}

# database_reachable: our own server takes connections; the suite's answers a query made with our password.
database_reachable() {
    if uses_suite_database; then
        docker compose exec -T postgres env PGCONNECT_TIMEOUT=5 psql -w -XAtc "select 1" < /dev/null > /dev/null
    else
        docker compose exec -T postgres pg_isready -q -t 5 -h 127.0.0.1 -U opencutroom -d opencutroom < /dev/null
    fi
}

# health: the container's own check only says that the app answers, so the database is asked here.
health() {
    require_env
    local line status=0
    line="$(service_state "$SERVICE")"
    if [[ "$line" == "running healthy" ]]; then
        log_success "$SERVICE: healthy"
    else
        log_error "$SERVICE: ${line:-not created}"
        status=1
    fi
    if uses_postgres; then
        if database_reachable; then
            log_success "database: reachable"
        else
            log_error "database: unreachable (./opencutroom.sh logs postgres)"
            status=1
        fi
    fi
    # What the app itself finds, with its settings and keys; a service that is off does not make the app unhealthy.
    [[ "$line" != "running healthy" ]] || docker compose exec -T "$SERVICE" cutroom services \
        || log_warn "Could not check the suite services"
    return "$status"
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
# (a failed command, Ctrl-C), by resume_app in on_exit.
stop_app() {
    local state
    state="$(service_state "$SERVICE")"
    [[ "$state" != running* ]] || RESUME_APP=true
    docker compose stop "$SERVICE"
}

# start_again: the start that ends a command which had stopped the app. A database that command started stays up.
start_again() {
    RESUME_APP=false
    DB_STARTED=false
    start
}

keep_app_stopped() {
    RESUME_APP=false
}

resume_app() {
    [[ "$RESUME_APP" == true ]] || return 0
    start_again
}

# stop_own_jobs: after a signal, a one-off container of this run that is still there. Stopped, not killed: a restore puts
# the data back on its way out.
stop_own_jobs() {
    local id
    for id in $(docker ps -q --filter "label=com.docker.compose.project=$(project_name)" --filter "label=$RUN_LABEL=$$"); do
        docker stop -t 60 "$id" > /dev/null || log_warn "Could not stop the container $id"
    done
}

on_exit() {
    [[ "$INTERRUPTED" != true ]] || stop_own_jobs
    [[ -z "$PARTIAL_FILE" ]] || rm -f "$PARTIAL_FILE"
    database_exit
    resume_app
    stop_started_database
}

# data_dir: CUTROOM_DATA_DIR from .env, which must name an existing folder.
data_dir() {
    local dir
    dir="${CUTROOM_DATA_DIR:-$(get_env_value CUTROOM_DATA_DIR)}"
    [[ -n "$dir" && -d "$dir" ]] || die "CUTROOM_DATA_DIR in .env is not a folder: ${dir:-unset}"
    printf '%s\n' "$dir"
}

# one_off ARGS...: `docker compose run` for a container that works and goes, labelled so that a later run finds it.
# Compose would call the database's container an orphan before a move has named it in COMPOSE_FILE, and advise
# --remove-orphans, which would remove it.
one_off() {
    COMPOSE_IGNORE_ORPHANS=true docker compose run --rm --no-deps -T \
        --label "$JOB_LABEL=$JOB" --label "$RUN_LABEL=$$" "$@"
}

# in_container ARGS...: a one-off container of the image with the data folder at /data, so the files are read and
# written as user 1000 whatever the host user is. The app itself is stopped meanwhile, so SQLite is at rest. tini is
# process 1, so that Ctrl-C and `docker stop` end the program (-g: a whole pipeline), which as process 1 would ignore them.
in_container() {
    one_off --entrypoint tini "$SERVICE" -g -- "$@"
}

# check_backup_room: ask before a backup that may not fit, so the app is not stopped for one that then fails. The data
# folder is measured uncompressed, in a container, as only user 1000 may read it all.
check_backup_room() {
    local size free
    size="$(in_container du -sk "${BACKUP_EXCLUDES[@]/.\//\/data\/}" /data 2> /dev/null | awk 'END { print $1 }')" || size=""
    free="$(df -Pk backups | awk 'NR == 2 { print $4 }')"
    if [[ ! "$size" =~ ^[0-9]+$ || ! "$free" =~ ^[0-9]+$ ]]; then
        log_warn "Could not measure the data folder or the free space"
        return 0
    fi
    ((free < size)) || return 0
    confirm "Only $((free / 1024)) MB free for backups, and the data folder is $((size / 1024)) MB before compression. \
Go on?" || die "not enough free space for the backup; nothing was changed"
}

# backups_folder: ./backups, private: what is in it holds keys and passwords.
backups_folder() {
    mkdir -p backups
    chmod 700 backups
}

# write_backup NAME [database]: NAME.tar.gz of the data folder, with the database in it as database.dump when asked, and
# .env as NAME.env. The app is stopped by the caller.
write_backup() {
    local file="$1"
    PARTIAL_FILE="$file.tar.gz.part"
    [[ "${2:-}" != database ]] || dump_into_data
    in_container tar -C /data "${BACKUP_EXCLUDES[@]}" -czf - . > "$PARTIAL_FILE" \
        || die "the backup failed; nothing was written"
    mv "$PARTIAL_FILE" "$file.tar.gz"
    PARTIAL_FILE=""
    remove_own_dump
    (
        umask 077
        cp .env "$file.env"
        # The release that made the backup, for going back to it. A comment, so the file is still an .env.
        [[ -z "$(tail -c 1 "$file.env")" ]] || echo >> "$file.env"
        echo "# OpenCutRoom $(cat VERSION)" >> "$file.env"
    )
    log_success "Backup written to $file.tar.gz, with .env as $file.env (it holds the password: keep both private)"
}

backup() {
    require_start
    data_dir > /dev/null
    local file database=""
    backups_folder
    check_backup_room
    file="backups/opencutroom_$(date +%Y%m%d_%H%M%S)"
    if uses_postgres; then
        database=database
        start_database
    fi
    stop_app
    write_backup "$file" "$database"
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
    # Downloaded models are in no backup: the install's move across, over any that an older backup brought.
    keep_models() {
        local from="$old/library/models" to="$data/library/models" path
        [[ -d "$from" ]] || return 0
        mkdir -p -- "$to" || return 1
        for path in "$from"/*; do
            rm -rf -- "${to:?}/${path##*/}" && mv -- "$path" "$to/" || return 1
        done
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
    if ! keep_models; then
        rm -rf -- "$new"
        echo "the restore is complete, but not every downloaded model could be kept; the rest are in $old" >&2
        return 0
    fi
    rm -rf -- "$new" "$old" || echo "the restore is complete, but $old could not be deleted" >&2
}

restore() {
    require_start
    local file="${1:-}" dir listing status=0 kind=""
    [[ -z "$file" || "$file" == /* ]] || file="$CALLER_DIR/$file"
    [[ -f "$file" ]] || die "usage: ./opencutroom.sh restore FILE (a .tar.gz made by backup)"
    # The whole archive is read before anything is touched: a cut-off file fails here, like any other wrong file.
    listing="$(tar -tzf "$file")" || die "$file is not a whole .tar.gz; nothing was changed"
    if grep -qxF "./$DATABASE_DUMP" <<< "$listing"; then
        kind=postgres
    elif grep -qxF ./cutroom.sqlite <<< "$listing"; then
        kind=sqlite
    else
        die "$file is not a backup of OpenCutRoom (no ./cutroom.sqlite or ./$DATABASE_DUMP in it); nothing was changed"
    fi
    if uses_postgres && [[ "$kind" == sqlite ]]; then
        die "$file is the backup of an install on SQLite, and this one uses PostgreSQL. It fits without \
docker-compose.postgres.yml in COMPOSE_FILE (./opencutroom.sh database move then brings it here); nothing was changed"
    fi
    if ! uses_postgres && [[ "$kind" == postgres ]]; then
        die "$file is the backup of an install on PostgreSQL, and this one uses SQLite. It fits with \
docker-compose.postgres.yml in COMPOSE_FILE (add it, then run ./setup-opencutroom.sh); nothing was changed"
    fi
    dir="$(data_dir)"
    confirm "Replace everything in $dir with $file?" || die "cancelled"
    if [[ "$kind" == postgres ]]; then
        start_database
        if ! check_dump "$file"; then
            stop_started_database
            die "the database dump in $file cannot be read; nothing was changed"
        fi
    fi
    stop_app
    [[ "$kind" != postgres ]] || replace_database "$file"
    in_container bash -c "$(declare -f replace_data); replace_data /data" < "$file" || status=$?
    case "$status" in
        0) ;;
        # 1 is replace_data's, or docker's before it ran anything; 125 to 127 are docker's too.
        1 | 125 | 126 | 127)
            die "the restore failed and the data folder is as it was (it needs free space for the backup's contents)"
            ;;
        *)
            keep_app_stopped
            # Half a folder: the database of before goes with the data of before.
            [[ "$kind" != postgres ]] || remove_dump_from_data
            die "the restore broke off (exit $status): $dir may be half replaced, so the app stays stopped. Your previous data is in $dir/.restore-old.*"
            ;;
    esac
    restored_database
    log_success "Data restored from $file"
    start_again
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
    refuse_running_job
    confirm "Remove the containers of $(project_name)? The data folder on the host is kept." || die "cancelled"
    docker compose down --remove-orphans
    log_info "Delete CUTROOM_DATA_DIR yourself if you no longer want the projects and films in it."
    if uses_suite_database; then
        log_info "The database stays on the suite's server."
    elif uses_postgres; then
        log_info "The database stays in the Docker volume $(database_volume); docker volume rm deletes it."
    fi
}

main() {
    local command="${1:-help}"
    [[ $# -eq 0 ]] || shift
    JOB="$command"
    [[ "$command" != database ]] || JOB+=" ${1:-}"
    trap on_exit EXIT
    trap 'INTERRUPTED=true; exit 130' INT
    trap 'INTERRUPTED=true; exit 143' TERM
    trap 'INTERRUPTED=true; exit 129' HUP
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
        database) database_command "$@" ;;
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
