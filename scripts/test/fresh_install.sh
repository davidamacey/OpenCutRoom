#!/bin/bash
# A fresh install as a new user makes it, beside any running instance: the one-line installer (setup-opencutroom.sh fed
# on stdin, files from file://), first start, health, the web page, sign-in, backup and restore (on PostgreSQL, with a
# setting changed in between), purge, which keeps the database's volume. Once with the
# GPU overlay, once without (a failing nvidia-smi first on PATH). Each instance is also updated by the one-liner from
# inside its folder, and started with a plain docker compose. It runs the image of the VERSION file already on this
# machine (scripts/build-push.sh --no-push builds it), or of FRESH_IMAGE_TAG: the installer then fetches a VERSION file
# that names that tag, so no other tag of the image is pulled or moved. After OpenAudio's scripts/test/fresh_install.sh.
#
# Status: pending its first wave run.
#
# Needs from setup-opencutroom.sh: fed on stdin, it fetches its files from OPENCUTROOM_RAW_BASE into OPENCUTROOM_DIR,
# and a new .env uses the published image (docker-compose.prod.yml).
#
# usage: [FRESH_MODES="gpu nogpu"] [CUTROOM_GPUS=N] [FRESH_IMAGE_TAG=T] [FRESH_KEEP=1] [FRESH_PUBLISHED=1]
#        scripts/test/fresh_install.sh
#   FRESH_PUBLISHED=1  after the release: the installer and its files from GitHub at the tag, the image from Docker Hub
#   FRESH_KEEP=1       keep a failed instance running for inspection instead of purging it
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=scripts/common.sh
source "$REPO/scripts/common.sh"

version="$(< "$REPO/VERSION")"
PUBLISHED="${FRESH_PUBLISHED:-}"
# The tag the instances run. A published run is the release's own.
tag="${FRESH_IMAGE_TAG:-$version}"
[[ -z "$PUBLISHED" ]] || tag="$version"
image="davidamacey/opencutroom:$tag"
installer_url="https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v$version/setup-opencutroom.sh"
ROOT="${FRESH_DIR:-$REPO/.claude/tmp/fresh}"
MODES="${FRESH_MODES:-gpu nogpu}"
PORT=6673
URL="http://127.0.0.1:$PORT"
GPUS="${CUTROOM_GPUS:-0}"

# Compose takes the shell's settings over the instance's .env: none of the caller's may reach the instance.
for name in $(compgen -e); do
    case "$name" in
        CUTROOM_* | COMPOSE_* | OPENCUTROOM_* | VERSION | ASSUME_YES) unset "$name" ;;
    esac
done

current=""
# The published run pulls :VERSION, which a live instance's .env may run from a local build: it is put back after.
kept_image=""
image_id() { docker image inspect --format '{{.Id}}' "$image" 2> /dev/null || true; }
cleanup() {
    local status=$?
    if [[ -n "$kept_image" && "$(image_id)" != "$kept_image" ]]; then
        docker tag "$kept_image" "$image" || echo "could not put $image back on $kept_image" >&2
    fi
    if [[ "$status" != 0 && -n "$current" && -f "$current/.env" ]]; then
        # Purge removes the containers, so their logs are kept beside the instance first.
        (cd "$current" && docker compose ps -a && docker compose logs --no-color --timestamps) \
            > "$current.compose.log" 2>&1 || true
        echo "container logs: $current.compose.log" >&2
        if [[ "${FRESH_KEEP:-}" == 1 ]]; then
            echo "FRESH_KEEP=1: $current and its containers are kept; purge them with opencutroom.sh purge" >&2
            return
        fi
    fi
    if [[ -n "$current" && -f "$current/.env" && -x "$current/opencutroom.sh" ]]; then
        (cd "$current" && ASSUME_YES=true ./opencutroom.sh purge) || true
    fi
    if [[ -n "$current" ]]; then
        # purge keeps the database's volume; a throwaway instance's goes with it.
        docker volume rm "$(database_volume)" > /dev/null 2>&1 || true
        rm -rf "$current"
    fi
}
trap cleanup EXIT

step() { printf '\n== %s\n' "$*"; }
fail() {
    echo "FAIL: $*" >&2
    exit 1
}

# http_status CURL_ARGS...: the response's status code (000 when there is none).
http_status() { curl -s -o /dev/null -w '%{http_code}' --max-time 30 "$@" || true; }

# expect_status CODE WHAT CURL_ARGS...
expect_status() {
    local want="$1" what="$2" got
    shift 2
    got="$(http_status "$@")"
    [[ "$got" == "$want" ]] || fail "$what answered $got, not $want"
}

check_host() {
    local tool
    for tool in docker curl; do
        command -v "$tool" > /dev/null || die "$tool is not installed"
    done
    # The container runs as user 1000 and has to write the data folder made here.
    [[ "$(id -u)" == 1000 ]] || die "run this as user 1000, the container's user"
    if (exec 3<> "/dev/tcp/127.0.0.1/$PORT") 2> /dev/null; then
        die "port $PORT is in use"
    fi
    if [[ -n "$PUBLISHED" ]]; then
        kept_image="$(image_id)"
    else
        docker image inspect "$image" > /dev/null 2>&1 \
            || die "no $image on this machine; run scripts/build-push.sh --no-push first"
    fi
}

# What the installer fetches from file://: the checkout's standalone files, with VERSION naming the tag to run.
stage_files() {
    local raw="$ROOT/raw" path
    for path in $(sed -n '/^STANDALONE_FILES=(/,/^)/{//!p}' "$REPO/setup-opencutroom.sh"); do
        mkdir -p "$(dirname "$raw/$path")"
        cp "$REPO/$path" "$raw/$path"
    done
    echo "$tag" > "$raw/VERSION"
}

# one_liner DIR PATH FROM [VAR=VALUE...]: the one-line installer run in FROM, with the settings of the instance in DIR.
one_liner() {
    local from="$3" settings=(
        PATH="$2" COMPOSE_PROJECT_NAME="$COMPOSE_PROJECT_NAME"
        CUTROOM_DATA_DIR="$1/data" CUTROOM_MEDIA_DIR="$1/media" CUTROOM_GPUS="$GPUS"
        # The live instance may hold 5673.
        CUTROOM_PORT="$PORT"
        # No such network, so the test never joins the live suite's.
        CUTROOM_SUITE_NETWORK=opencutroom-fresh-none
        "${@:4}"
    )
    (
        cd "$from"
        if [[ -n "$PUBLISHED" ]]; then
            curl -fsSL --retry 3 --max-time 300 "$installer_url" | env "${settings[@]}" bash -s -- --yes
        else
            env "${settings[@]}" OPENCUTROOM_RAW_BASE="file://$ROOT/raw" bash -s -- --yes < "$REPO/setup-opencutroom.sh"
        fi
    )
}

# install DIR PATH: the first install, run outside the checkout so it cannot take it for a clone.
install_instance() {
    local dir="$1"
    one_liner "$dir" "$2" "$ROOT" OPENCUTROOM_DIR="$dir"
    [[ -f "$dir/.env" && -x "$dir/opencutroom.sh" ]] || fail "the installer left no .env or opencutroom.sh"
}

# The one-liner run again inside the install folder, with no folder named, updates that install.
update_in_place() {
    local dir="$1" password
    password="$(get_env_value CUTROOM_PASSWORD)"
    one_liner "$dir" "$2" "$dir"
    [[ ! -e "$dir/opencutroom" ]] || fail "the update inside the install folder made a second install"
    [[ "$(get_env_value CUTROOM_PASSWORD)" == "$password" ]] || fail "the update changed the password"
}

# Compose without opencutroom.sh, as the docs give it: the tag in front of a command that starts the app, and nothing
# in front of one that only looks.
plain_compose() {
    local found
    found="$(env -u VERSION docker compose ps -q app)"
    [[ -n "$found" ]] || fail "a plain docker compose ps does not show the app"
    env -u VERSION PATH="$1" bash -c 'VERSION="$(cat VERSION)" docker compose up -d --wait --wait-timeout 300'
}

sign_in() {
    local jar="$1" password got
    password="$(get_env_value CUTROOM_PASSWORD)"
    [[ -n "$password" ]] || fail ".env has no generated password"
    expect_status 401 "/api/status without a session" "$URL/api/status"
    # From stdin, so the password is in no command line.
    got="$(printf '{"password":"%s"}' "$password" \
        | http_status -c "$jar" -H 'Content-Type: application/json' --data-binary @- "$URL/auth/login")"
    [[ "$got" == 204 ]] || fail "sign-in answered $got"
    expect_status 200 "/api/status signed in" -b "$jar" "$URL/api/status"
}

# set_setting JAR VALUE, has_setting JAR VALUE: the transcription model's name, a setting that takes any text.
set_setting() {
    expect_status 200 "changing a setting" -b "$1" -X PATCH -H 'Content-Type: application/json' \
        -d "{\"transcribe_model\":\"$2\"}" "$URL/api/settings"
}
has_setting() { [[ "$(curl -s --max-time 30 -b "$1" "$URL/api/settings")" == *"\"transcribe_model\":\"$2\""* ]]; }

# A file, a setting and the session, all saved by a backup, are gone or changed and then back after its restore.
backup_and_restore() {
    local jar="$1" marker="$PWD/data/fresh-marker" archives
    echo kept > "$marker"
    set_setting "$jar" fresh-saved
    ./opencutroom.sh backup
    archives=(backups/opencutroom_*.tar.gz)
    grep -qxF ./database.dump <<< "$(tar -tzf "${archives[0]}")" || fail "the backup holds no database"
    rm "$marker"
    set_setting "$jar" fresh-changed
    expect_status 204 "sign-out" -X POST -b "$jar" "$URL/auth/logout"
    expect_status 401 "/api/status signed out" -b "$jar" "$URL/api/status"
    ASSUME_YES=true ./opencutroom.sh restore "${archives[0]}"
    [[ "$(cat "$marker" 2> /dev/null)" == kept ]] || fail "the restore did not bring the data file back"
    expect_status 200 "/api/status with the restored session" -b "$jar" "$URL/api/status"
    has_setting "$jar" fresh-saved || fail "the restore did not bring the setting back"
}

# What is left of this instance after purge.
left_over() {
    local filter="label=com.docker.compose.project=$COMPOSE_PROJECT_NAME"
    docker ps -aq --filter "$filter"
    docker volume ls -q --filter "$filter"
    docker network ls -q --filter "$filter"
}

run_mode() {
    local mode="$1" dir="$ROOT/$1" path="$PATH" files left
    case "$mode" in gpu | nogpu) ;; *) die "unknown mode: $mode (gpu or nogpu)" ;; esac
    [[ ! -e "$dir" ]] || die "$dir exists; remove it (and purge its instance) first"
    export COMPOSE_PROJECT_NAME="opencutroom-fresh-$mode" VERSION="$tag"
    [[ -z "$(left_over)" ]] || die "$COMPOSE_PROJECT_NAME already exists in Docker; remove it first"
    if [[ "$mode" == nogpu ]]; then
        mkdir -p "$ROOT/fakebin"
        printf '#!/bin/sh\necho "NVIDIA-SMI has failed" >&2\nexit 9\n' > "$ROOT/fakebin/nvidia-smi"
        chmod +x "$ROOT/fakebin/nvidia-smi"
        path="$ROOT/fakebin:$PATH"
    fi
    current="$dir"

    step "$mode: install with the one-line installer"
    install_instance "$dir" "$path"
    cd "$dir"
    files=":$(get_env_value COMPOSE_FILE):"
    [[ "$files" == *:docker-compose.prod.yml:* ]] || fail "a new .env does not use the published image"
    [[ "$files" == *:docker-compose.postgres.yml:* && -s secrets/db_password ]] \
        || fail "a new install is not on PostgreSQL with a password of its own"
    if [[ "$mode" == gpu ]]; then
        [[ "$files" == *:docker-compose.gpu.yml:* ]] || fail "the GPU overlay was not added"
    else
        [[ "$files" != *:docker-compose.gpu.yml:* ]] || fail "the GPU overlay was added without a GPU"
    fi

    # A local image with the release's tag would otherwise stand in for the published one.
    [[ -z "$PUBLISHED" ]] || docker compose pull --policy always

    step "$mode: first start, health and the web page"
    PATH="$path" ./opencutroom.sh start
    PATH="$path" ./opencutroom.sh health
    expect_status 200 /healthz "$URL/healthz"
    expect_status 200 "the web page" "$URL/"

    step "$mode: update inside the install folder"
    update_in_place "$dir" "$path"

    step "$mode: a plain docker compose"
    plain_compose "$path"
    PATH="$path" ./opencutroom.sh health

    step "$mode: sign in"
    sign_in "$dir/cookies.txt"

    if [[ "${FRESH_JOURNEY:-}" == 1 ]]; then
        step "$mode: add footage, transcribe, cut by a word, export"
        E2E_ATTACH_APP="$COMPOSE_PROJECT_NAME-app" E2E_PASSWORD="$(get_env_value CUTROOM_PASSWORD)" \
            E2E_TRANSCRIPT=1 "$REPO/scripts/e2e.sh" live-transcript
    fi

    step "$mode: backup and restore"
    backup_and_restore "$dir/cookies.txt"

    step "$mode: purge"
    ASSUME_YES=true ./opencutroom.sh purge
    docker volume rm "$(database_volume)" > /dev/null || fail "purge did not keep the database's volume"
    left="$(left_over)"
    [[ -z "$left" ]] || fail "purge left containers, volumes or networks of $COMPOSE_PROJECT_NAME"
    cd "$REPO"
    rm -rf "$dir"
    current=""
    echo "$mode: PASS"
}

check_host
mkdir -p "$ROOT"
[[ -n "$PUBLISHED" ]] || stage_files
for mode in $MODES; do
    run_mode "$mode"
done
rm -rf "$ROOT/fakebin" "$ROOT/raw"
rmdir "$ROOT" 2> /dev/null || true
echo "fresh install: PASS ($MODES)"
