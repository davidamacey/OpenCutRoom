#!/bin/bash
# opencutroom.sh on a copy of the project: which docker compose calls each command makes, with a fake docker.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export DOCKER_LOG="$tmp/docker.log"
fake_docker "$tmp/bin"
project="$tmp/project"
project_copy "$project"
unset COMPOSE_FILE COMPOSE_PROJECT_NAME CUTROOM_DATA_DIR CUTROOM_BIND_ADDR CUTROOM_PORT DOCKER_PS DOCKER_RUN_OUT DOCKER_RUN_IN \
    DOCKER_RUN_FAIL

# run [VAR=VALUE...] -- ARGS...: sets $status, $output and $calls (the docker calls, one a line).
run() {
    local vars=()
    while [[ "$1" != -- ]]; do
        vars+=("$1")
        shift
    done
    shift
    : > "$DOCKER_LOG"
    status=0
    output="$(env "${vars[@]}" bash "$project/opencutroom.sh" "$@" 2>&1 < /dev/null)" || status=$?
    calls="$(grep -vE '^(info|compose version)$' "$DOCKER_LOG" || true)"
}

run -- start
check "no .env is refused" 1 "$status"
check_contains "with the way out" "setup-opencutroom.sh" "$output"

cat > "$project/.env" << ENV
COMPOSE_FILE=docker-compose.yml
CUTROOM_DATA_DIR=$tmp/data
ENV
mkdir -p "$tmp/data"
version="$(< "$project/VERSION")"

run -- start
check "start waits for health" "compose up -d --wait --wait-timeout 300" "$calls"
check_contains "and says where to open it" "http://127.0.0.1:5673" "$output"
echo "CUTROOM_PORT=6001" >> "$project/.env"
run -- start
check_contains "CUTROOM_PORT of .env is the port named" "http://127.0.0.1:6001" "$output"
run CUTROOM_PORT=6002 -- start
check_contains "the shell's CUTROOM_PORT wins, as in Compose" "http://127.0.0.1:6002" "$output"
echo "CUTROOM_BIND_ADDR=0.0.0.0" >> "$project/.env"
run -- restart
check_contains "and with another address" "port 6001 on 0.0.0.0" "$output"
sed -i '/^CUTROOM_PORT=\|^CUTROOM_BIND_ADDR=/d' "$project/.env"
# The host side follows CUTROOM_PORT; the port inside the container never changes.
check "docker-compose.yml publishes CUTROOM_PORT, 5673 unless set" \
    '    ports: ["${CUTROOM_BIND_ADDR:-127.0.0.1}:${CUTROOM_PORT:-5673}:5673"]' \
    "$(grep '^    ports:' "$ROOT/docker-compose.yml")"
run -- start --build
check "start --build builds" "compose up -d --wait --wait-timeout 300 --build" "$calls"
run -- start --bogus
check "an unknown start option is refused" 1 "$status"
run -- up --build
check "up is the old name of start" "compose up -d --wait --wait-timeout 300 --build" "$calls"
run -- stop
check "stop" "compose down" "$calls"
run -- down
check "down is the old name of stop" "compose down" "$calls"
run -- restart
check "restart stops, then starts" $'compose down\ncompose up -d --wait --wait-timeout 300' "$calls"
run -- logs app
check "logs follow a service" "compose logs -f --tail 200 app" "$calls"
run -- build --no-cache
check "build passes its options" "compose build --no-cache" "$calls"
run -- shell
check "shell opens bash in the app" "compose exec app bash" "$calls"

run DOCKER_PS="app running healthy" -- health
check "a healthy app" 0 "$status"
run DOCKER_PS="app running starting" -- health
check "a starting app is not healthy" 1 "$status"
check_contains "and says its state" "running starting" "$output"
run DOCKER_PS="" -- health
check "a missing app is not healthy" 1 "$status"

run -- update
check "update rebuilds a checkout" \
    $'compose build --pull\ncompose up -d --wait --wait-timeout 300' "$calls"
run COMPOSE_FILE=docker-compose.yml:docker-compose.prod.yml -- update
check "update pulls published images" $'compose pull\ncompose up -d --wait --wait-timeout 300' "$calls"
check_contains "of this checkout's release" "$version" "$output"

# backup: stop, tar the data folder in a container, copy .env, start again when it was running.
run DOCKER_PS="app running healthy" DOCKER_RUN_OUT="archive-bytes" -- backup
check "a backup succeeds" 0 "$status"
archive="$(ls "$project"/backups/opencutroom_*.tar.gz)"
check "the archive holds what tar wrote" archive-bytes "$(cat "$archive")"
check "the .env copy is beside it" "$(cat "$project/.env")" "$(cat "${archive%.tar.gz}.env")"
check "and private" 600 "$(stat -c %a "${archive%.tar.gz}.env")"
check "the backups folder is private" 700 "$(stat -c %a "$project/backups")"
check_contains "the app is stopped first" "compose stop app" "$calls"
check_contains "tar runs in the image, without scratch" \
    "run --rm --no-deps -T --entrypoint tar app -C /data --exclude=./tmp --exclude=./home/.cache -czf - ." "$calls"
check "and it is started again" "compose up -d --wait --wait-timeout 300" "$(tail -n1 <<< "$calls")"
rm -rf "$project/backups"
run DOCKER_PS="app exited" -- backup
check "a stopped app stays stopped" "" "$(grep 'compose up' <<< "$calls" || true)"
rm -rf "$project/backups"
run DOCKER_PS="app running healthy" DOCKER_RUN_FAIL=1 -- backup
check "a failed backup fails" 1 "$status"
check "and leaves no archive" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
check "and starts the app again" "compose up -d --wait --wait-timeout 300" "$(tail -n1 <<< "$calls")"
run CUTROOM_DATA_DIR="$tmp/none" -- backup
check "a missing data folder is refused" 1 "$status"

# restore: asks (yes here), stops, unpacks from stdin, starts.
echo "backup-bytes" > "$tmp/b.tar.gz"
run -- restore "$tmp/b.tar.gz"
check "restore without an answer is cancelled" 1 "$status"
check "and touches nothing" "" "$calls"
run ASSUME_YES=true DOCKER_RUN_IN="$tmp/received" -- restore "$tmp/b.tar.gz"
check "restore with yes succeeds" 0 "$status"
check "the backup goes into the container" backup-bytes "$(cat "$tmp/received")"
check_contains "which empties /data and unpacks" "find /data -mindepth 1 -delete && tar -C /data -xzf -" "$calls"
check "then starts" "compose up -d --wait --wait-timeout 300" "$(tail -n1 <<< "$calls")"
run ASSUME_YES=true -- restore "$tmp/missing.tar.gz"
check "a missing file is refused" 1 "$status"

run ASSUME_YES=true -- purge
check "purge removes the containers only" "compose down --remove-orphans" "$calls"
check "and keeps the data folder" yes "$([[ -d "$tmp/data" ]] && echo yes)"
run -- clean
check_contains "clean is limited to this instance" "label=com.docker.compose.project=opencutroom" "$calls"

# push hands over to scripts/build-push.sh with its options; its release checks are stubbed here (test_build_push.sh).
mkdir -p "$project/scripts/release"
cp "$ROOT/scripts/build-push.sh" "$project/scripts/"
printf '#!/bin/sh\n' | tee "$project/scripts/release/check_image_contents.sh" > "$project/scripts/release/trivy_gate.sh"
printf '#!/bin/sh\n' > "$tmp/bin/trivy"
chmod +x "$project/scripts/release/"*.sh "$tmp/bin/trivy"
run -- push --no-push --version=1.2.3
check "push succeeds" 0 "$status"
check "push builds with the options given, and --no-push pushes nothing" \
    "build --target runtime --tag davidamacey/opencutroom:1.2.3 --tag davidamacey/opencutroom:latest ." "$calls"

run -- help
check_contains "help lists the commands" "restore FILE" "$output"
check_contains "and push" "push [options]" "$output"
run -- bogus
check "an unknown command fails" 1 "$status"

# The gate overlay binds the port to this computer, whatever CUTROOM_BIND_ADDR says.
echo "CUTROOM_BIND_ADDR=192.0.2.10" >> "$project/.env"
run -- start
check_contains "a bind address is named" "port 5673 on 192.0.2.10" "$output"
run COMPOSE_FILE=docker-compose.yml:docker-compose.gate.yml -- start
check_contains "behind the gate it is this computer only" "http://127.0.0.1:5673" "$output"
sed -i '/^CUTROOM_BIND_ADDR=/d' "$project/.env"
finish
