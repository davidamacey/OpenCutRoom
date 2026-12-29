#!/usr/bin/env bash
# Start a throwaway OpenCutRoom stack, run the Playwright suite against it, keep the report and remove the stack.
# See docs-site/docs/developer-guide/development.md. Arguments go to `playwright test`.
#
# The stack gets its own password, data folder and media folder (frontend/e2e/fixtures) under .claude/tmp/e2e/, and
# reads no .env. E2E_ASSISTANT=1 and E2E_HEARTH=1 add the model key or Hearth from an env file (E2E_ENV_FILE,
# default .env), which Docker Compose reads; this script never does. E2E_TRANSCRIPT=1 adds the built-in transcriber's
# spec, which downloads the Whisper model. The stack keeps its data in PostgreSQL, as a new install does;
# E2E_DATABASE=sqlite runs it on SQLite.
#
# E2E_ATTACH_APP=CONTAINER with E2E_PASSWORD runs only the browser, against an app that already runs (a fresh install):
# no stack is started or removed.
#
# The browser runs in Playwright's image, in the app container's network. On the host, Chromium fails every request in
# flight with ERR_NETWORK_CHANGED when an interface comes or goes, as they do whenever any container starts or stops.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$root/.claude/tmp/e2e"
artifacts="$root/frontend/e2e/.artifacts"
port="${E2E_PORT:-5673}"
assistant="${E2E_ASSISTANT:-0}"
hearth="${E2E_HEARTH:-0}"
transcript="${E2E_TRANSCRIPT:-0}"
attach="${E2E_ATTACH_APP:-}"
database="${E2E_DATABASE:-postgres}"
app="${attach:-opencutroom-e2e-app}"
browser=opencutroom-e2e-browser
browser_image=
compose=()
# Tests at a time; main raises it for a whole run on its own stack.
workers=1

die() {
    echo "e2e: $*" >&2
    exit 1
}

check_host() {
    [[ "$database" == postgres || "$database" == sqlite ]] || die "E2E_DATABASE is postgres or sqlite"
    command -v docker > /dev/null || die "docker is not installed"
    docker compose version > /dev/null 2>&1 || die "the docker compose plugin is not installed"
    [[ -f "$root/frontend/node_modules/@playwright/test/package.json" ]] || die "run npm install in frontend/ first"
    [[ -d "$root/frontend/node_modules/@scarlet/timeline" ]] || die "run engine/prepare.sh first"
    # The container runs as user 1000 and has to write the data folder made here.
    [[ "$(id -u)" == 1000 ]] || die "run this as user 1000, the container's user"
    if [[ -z "$attach" ]] && (exec 3<> "/dev/tcp/127.0.0.1/$port") 2> /dev/null; then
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
CUTROOM_MASKS_URL=
CUTROOM_AUDIO_GRPC_URL=
CUTROOM_OPENPROCESSOR_WRITE_KEY=
CUTROOM_TRANSCRIBE_CLIENT=
CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE=
CUTROOM_TRANSCRIBE_BACKEND_URL=
CUTROOM_TRANSCRIBE_BACKEND_TOKEN=
END
    # A run against Hearth takes its address and key from the developer's .env.
    [[ "$hearth" == 1 ]] || printf '%s\n' CUTROOM_HEARTH_URL= CUTROOM_HEARTH_KEY= >> "$work/stack.env"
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
      CUTROOM_OPENPROCESSOR_WRITE_KEY_FILE: !reset null
      CUTROOM_TRANSCRIBE_BACKEND_TOKEN_FILE: !reset null
      # Scarlet makes no proxies and reads no pictures ahead: what a test sees is what the page asked for.
      SCARLET_BACKGROUND_PREP: "0"
END
    # With a transcriber every added file is transcribed, which first downloads about 1 GB of models. Only the
    # transcript run wants that: elsewhere the engine is pointed past its bundled whisper.cpp.
    [[ "$transcript" == 1 ]] || printf '      SCARLET_BIN_DIR: /nonexistent\n' >> "$work/override.yml"
    # A database password of this run's own, never the checkout's.
    if [[ "$database" == postgres ]]; then
        head -c 48 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' > "$work/db_password"
        printf 'secrets:\n  db_password:\n    file: %s\n' "$work/db_password" >> "$work/override.yml"
    fi
}

compose_command() {
    compose=(docker compose --project-directory "$root")
    local files=(-f "$root/docker-compose.yml")
    [[ "$database" != postgres ]] || files+=(-f "$root/docker-compose.postgres.yml")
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

build_browser() {
    local version
    version="$(sed -n 's/^  "version": "\(.*\)",\{0,1\}$/\1/p' "$root/frontend/node_modules/@playwright/test/package.json")"
    [[ -n "$version" ]] || die "no version in @playwright/test's package.json"
    browser_image="$browser:$version"
    docker build --tag "$browser_image" --build-arg "PLAYWRIGHT_VERSION=$version" - \
        < "$root/frontend/e2e/support/browser.Dockerfile"
}

# Arguments go to `playwright test`. Everything is mounted where it is on the host, so links between packages (and a
# worktree's links into the main checkout) still lead somewhere. The password goes by name, not on the command line.
run_browser() {
    local modules scarlet
    modules="$(realpath "$root/frontend/node_modules")"
    scarlet="$(realpath "$modules/@scarlet/timeline/../..")"
    E2E_PASSWORD="$password" docker run --rm --init --name "$browser" \
        --network "container:$app" --shm-size 1g --user "$(id -u):$(id -g)" \
        --volume "$root/frontend:$root/frontend:ro" \
        --volume "$artifacts:$artifacts" \
        --volume "$modules:$modules:ro" \
        --volume "$scarlet:$scarlet:ro" \
        --workdir "$root/frontend" --env HOME=/tmp --env "BASE_URL=http://127.0.0.1:5673" \
        --env E2E_PASSWORD --env "E2E_ASSISTANT=$assistant" --env "E2E_HEARTH=$hearth" \
        --env "E2E_TRANSCRIPT=$transcript" --env "E2E_WORKERS=$workers" \
        --env E2E_ENGINE --env E2E_SEPARATION --env E2E_LIBRARY --env E2E_SPEAKERS \
        "$browser_image" node_modules/.bin/playwright test "$@"
}

# The browser alone, against an app somebody else started and will remove.
run_attached() {
    local password="${E2E_PASSWORD:?E2E_ATTACH_APP needs E2E_PASSWORD, the password of that app}"
    mkdir -p "$artifacts"
    rm -rf "${artifacts:?}/report" "${artifacts:?}/results"
    build_browser
    trap 'docker rm --force "$browser" > /dev/null 2>&1 || true; rm -f "$artifacts/auth.json"' EXIT
    run_browser "$@"
}

finish() {
    local status=$?
    trap - EXIT
    docker rm --force "$browser" > /dev/null 2>&1 || true
    "${compose[@]}" logs --no-color > "$work/stack.log" 2>&1 || true
    "${compose[@]}" down --remove-orphans --volumes || echo "e2e: the stack did not stop" >&2
    rm -rf "${work:?}/data" "${work:?}/media" "$work/stack.env" "$work/override.yml" "$work/db_password"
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
    if [[ -n "$attach" ]]; then
        run_attached "$@"
        return
    fi
    # A whole run has the stack to itself, so its tests go side by side. Chosen files stay one at a time: the tests
    # tagged @alone run after all the others, and would bring them all along.
    [[ $# -gt 0 ]] || workers="${E2E_WORKERS:-4}"
    mkdir -p "$work"
    rm -rf "${work:?}/data" "${work:?}/media"
    mkdir "$work/data" "$work/media"
    cp "$root"/frontend/e2e/fixtures/* "$work/media/"
    mkdir -p "$artifacts"
    rm -rf "${artifacts:?}/report" "${artifacts:?}/results"
    build_browser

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
    # A database left by a run that was killed has another password.
    "${compose[@]}" down --remove-orphans --volumes
    "${compose[@]}" "${up[@]}"

    [[ "$assistant" == 1 ]] || echo "e2e: assistant specs not run; set E2E_ASSISTANT=1 (a model key)"
    [[ "$hearth" == 1 ]] || echo "e2e: generation specs not run; set E2E_HEARTH=1"
    run_browser "$@"
}

main "$@"
