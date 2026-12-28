#!/bin/bash
# opencutroom.sh on a copy of the project: which docker compose calls each command makes, with a fake docker.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=scripts/common.sh
source "$ROOT/scripts/common.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export DOCKER_LOG="$tmp/docker.log"
# No Claude Code from this computer: the tests that want one put a fake on PATH.
PATH="$(tr ':' '\n' <<< "$PATH" | while read -r dir; do [[ -x "$dir/claude" ]] || printf '%s:' "$dir"; done)"
PATH="${PATH%:}"
fake_docker "$tmp/bin"
# With FAKE_DATA set, `compose run` runs the container's command here, with that folder wherever it says /data, so a
# restore is checked by what is in the folder afterwards. INTERRUPT then signals the script that called docker.
mv "$tmp/bin/docker" "$tmp/bin/docker.shared"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
if [[ "$1 $2" == "compose run" && -n "${FAKE_DATA:-}" ]]; then
    while [[ "$1" != --entrypoint ]]; do shift; done
    program="$2"
    shift 3
    echo "compose run $program" >> "$DOCKER_LOG"
    args=()
    for arg in "$@"; do args+=("${arg//\/data/$FAKE_DATA}"); done
    status=0
    PATH="$FAKE_CONTAINER_BIN:$PATH" "$program" "${args[@]}" || status=$?
    [[ -z "${INTERRUPT:-}" ]] || kill -TERM "$PPID"
    exit "$status"
fi
case "$*" in
    "compose "*build* | "compose "*pull* | "compose "*up*) echo "${VERSION:-}" >> "$DOCKER_LOG.version" ;;
esac
if [[ -n "${DOCKER_UP_FAIL:-}" ]]; then
    case "$*" in
        "compose up"*)
            echo "$*" >> "$DOCKER_LOG"
            exit 1
            ;;
        "compose logs"*) echo "app-1  | set CUTROOM_PASSWORD" ;;
    esac
fi
exec "${0%/*}/docker.shared" "$@"
FAKE
chmod +x "$tmp/bin/docker"
# The container's programs that can be told to fail. mv: a source matching $MV_FAIL or $MV_FAIL2 is not moved; after
# moving one matching $MV_SIGNAL the script that called mv is sent TERM. tar: with TAR_FAIL an unpack stops half way.
export FAKE_CONTAINER_BIN="$tmp/container-bin"
mkdir -p "$FAKE_CONTAINER_BIN"
cat > "$FAKE_CONTAINER_BIN/mv" << FAKE
#!/bin/bash
source="\$1"
[[ "\$source" != -- ]] || source="\$2"
[[ -z "\${MV_FAIL:-}" || "\$source" != \$MV_FAIL ]] || exit 1
[[ -z "\${MV_FAIL2:-}" || "\$source" != \$MV_FAIL2 ]] || exit 1
$(command -v mv) "\$@" || exit 1
[[ -z "\${MV_SIGNAL:-}" || "\$source" != \$MV_SIGNAL ]] || kill -TERM "\$PPID"
FAKE
cat > "$FAKE_CONTAINER_BIN/tar" << FAKE
#!/bin/bash
if [[ -n "\${TAR_FAIL:-}" && " \$* " == *" -xzf "* ]]; then
    cat > /dev/null
    echo half > "\$2/cutroom.sqlite"
    echo "tar: write error: No space left on device" >&2
    exit 2
fi
exec $(command -v tar) "\$@"
FAKE
chmod +x "$FAKE_CONTAINER_BIN/mv" "$FAKE_CONTAINER_BIN/tar"
project="$tmp/project"
project_copy "$project"
unset COMPOSE_FILE COMPOSE_PROJECT_NAME CUTROOM_DATA_DIR CUTROOM_BIND_ADDR CUTROOM_PORT DOCKER_PS DOCKER_RUN_OUT DOCKER_RUN_IN \
    DOCKER_RUN_FAIL CLAUDE_CODE_HOST_BIN

# run [VAR=VALUE...] -- ARGS...: sets $status, $output and $calls (the docker calls, one a line).
run() {
    local vars=()
    while [[ "$1" != -- ]]; do
        vars+=("$1")
        shift
    done
    shift
    : > "$DOCKER_LOG"
    : > "$DOCKER_LOG.version"
    status=0
    output="$(env "${vars[@]}" bash "$project/opencutroom.sh" "$@" 2>&1 < /dev/null)" || status=$?
    calls="$(grep -vE '^(info|compose version( --short)?)$' "$DOCKER_LOG" || true)"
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
check "start waits for health" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$calls"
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
# A start that fails says why: the last lines of the app's log and where to read on.
run DOCKER_UP_FAIL=1 -- start
check "a failed start fails" 1 "$status"
check_contains "it prints the app's last log lines" "compose logs --no-color --tail 30 app" "$calls"
check_contains "which reach the user" "set CUTROOM_PASSWORD" "$output"
check_contains "and links the troubleshooting page" \
    "https://davidamacey.github.io/OpenCutRoom/docs/operations/troubleshooting" "$output"
check "and does not claim it is open" "" "$(grep 'http://127.0.0.1:5673' <<< "$output" || true)"
run -- start --build
check "start --build builds" "compose up -d --wait --wait-timeout 300 --remove-orphans --build" "$calls"
run -- start --bogus
check "an unknown start option is refused" 1 "$status"
run -- up --build
check "up is the old name of start" "compose up -d --wait --wait-timeout 300 --remove-orphans --build" "$calls"
run -- stop
check "stop" "compose down --remove-orphans" "$calls"
run -- down
check "down is the old name of stop" "compose down --remove-orphans" "$calls"
run -- restart
check "restart stops, then starts" $'compose down --remove-orphans\ncompose up -d --wait --wait-timeout 300 --remove-orphans' "$calls"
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

# The mounted Claude Code updates itself and drops old versions, and Compose refuses a missing file. The path is
# repaired before anything is stopped; without a claude on PATH the command says so and leaves the app alone.
cp "$project/.env" "$tmp/env.before"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.claude.yml "$project/.env"
set_env_value CLAUDE_CODE_HOST_BIN "$tmp/claude/versions/1" "$project/.env"
mkdir -p "$tmp/claude/versions" "$tmp/claude/bin"
printf '#!/bin/sh\n' > "$tmp/claude/versions/2"
chmod +x "$tmp/claude/versions/2"
ln -s ../versions/2 "$tmp/claude/bin/claude"
for command in start restart update backup; do
    set_env_value CLAUDE_CODE_HOST_BIN "$tmp/claude/versions/1" "$project/.env"
    run PATH="$tmp/claude/bin:$PATH" DOCKER_PS="app running healthy" -- "$command"
    check "$command finds a Claude Code that moved" "0 $tmp/claude/versions/2" \
        "$status $(get_env_value CLAUDE_CODE_HOST_BIN "$project/.env")"
    set_env_value CLAUDE_CODE_HOST_BIN "$tmp/claude/versions/1" "$project/.env"
    run DOCKER_PS="app running healthy" -- "$command"
    check "$command without any Claude Code fails" 1 "$status"
    check_contains "and says what to do ($command)" "docker-compose.claude.yml" "$output"
    check "before the app is stopped ($command)" "" "$(grep -E 'down|stop|up' <<< "$calls" || true)"
done
run DOCKER_PS="app running healthy" -- stop
check "stop does not need it" 0 "$status"
mv "$tmp/env.before" "$project/.env"
rm -rf "$project/backups"

run -- update
check "update rebuilds a checkout" \
    $'compose build --pull\ncompose up -d --wait --wait-timeout 300 --remove-orphans' "$calls"
# A build has its own tag, so it can never stand in for the published image of the same release.
check "a build is tagged apart from the published image" "$version-local" "$(sort -u "$DOCKER_LOG.version")"
run COMPOSE_FILE=docker-compose.yml:docker-compose.prod.yml -- update
check "update pulls published images, also a tag that is already here" \
    $'compose pull --policy always app\ncompose up -d --wait --wait-timeout 300 --remove-orphans' "$calls"
check "and they have the release's tag" "$version" "$(sort -u "$DOCKER_LOG.version")"
check_contains "of this checkout's release" "$version" "$output"

# backup: stop, tar the data folder in a container, copy .env, start again when it was running.
run DOCKER_PS="app running healthy" DOCKER_RUN_OUT="archive-bytes" -- backup
check "a backup succeeds" 0 "$status"
archive="$(ls "$project"/backups/opencutroom_*.tar.gz)"
check "the archive holds what tar wrote" archive-bytes "$(cat "$archive")"
check "the .env copy is beside it, with the release that made the backup" \
    "$(cat "$project/.env")"$'\n'"# OpenCutRoom $version" "$(cat "${archive%.tar.gz}.env")"
check "and private" 600 "$(stat -c %a "${archive%.tar.gz}.env")"
check "the backups folder is private" 700 "$(stat -c %a "$project/backups")"
check_contains "the app is stopped first" "compose stop app" "$calls"
check_contains "tar runs in the image, without scratch" \
    "run --rm --no-deps -T --entrypoint tar app -C /data --exclude=./tmp --exclude=./home/.cache --exclude=./.restore-* -czf - ." "$calls"
check "and it is started again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"
rm -rf "$project/backups"
run DOCKER_PS="app exited" -- backup
check "a stopped app stays stopped" "" "$(grep 'compose up' <<< "$calls" || true)"
rm -rf "$project/backups"
run DOCKER_PS="app running healthy" DOCKER_RUN_FAIL=1 -- backup
check "a failed backup fails" 1 "$status"
check "and leaves no archive" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
check "and starts the app again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"

# The data folder's size is measured before the app is stopped: a backup that does not fit is not started.
mkdir -p "$tmp/full"
printf '#!/bin/bash\nprintf "Filesystem 1024-blocks Used Available Capacity Mounted\\nfake 100 99 1 99%%%% /\\n"\n' \
    > "$tmp/full/df"
chmod +x "$tmp/full/df"
rm -rf "$project/backups"
head -c 100000 /dev/urandom > "$tmp/data/clip"
run DOCKER_PS="app running healthy" FAKE_DATA="$tmp/data" PATH="$tmp/full:$PATH" -- backup
check "a backup without room fails" 1 "$status"
check_contains "and says so" "free" "$output"
check "without stopping the app" "" "$(grep -E 'compose (stop|up)' <<< "$calls" || true)"
check "and writes nothing" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
run ASSUME_YES=true DOCKER_PS="app running healthy" FAKE_DATA="$tmp/data" PATH="$tmp/full:$PATH" -- backup
check "told to go on, it does" 0 "$status"
rm -rf "$project/backups" "$tmp/data/clip"

# Whatever ends a backup after the stop, the app is started again and no half archive stays.
mkdir -p "$tmp/host-bin"
printf '#!/bin/bash\n[[ -z "${CP_FAIL:-}" ]] || exit 1\nexec %q "$@"\n' "$(command -v cp)" > "$tmp/host-bin/cp"
chmod +x "$tmp/host-bin/cp"
rm -rf "$project/backups"
run DOCKER_PS="app running healthy" CP_FAIL=1 PATH="$tmp/host-bin:$PATH" -- backup
check "a backup that cannot copy .env fails" 1 "$status"
check "and starts the app again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"
rm -rf "$project/backups" "$tmp/data"
mkdir -p "$tmp/data"
run DOCKER_PS="app running healthy" FAKE_DATA="$tmp/data" INTERRUPT=1 -- backup
check "an interrupted backup fails" 143 "$status"
check "and starts the app again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"
check "and leaves no half archive" "" "$(ls "$project"/backups/)"
rm -rf "$project/backups"
run DOCKER_PS="app exited" FAKE_DATA="$tmp/data" INTERRUPT=1 -- backup
check "an interrupted backup leaves a stopped app stopped" "" "$(grep 'compose up' <<< "$calls" || true)"
run CUTROOM_DATA_DIR="$tmp/none" -- backup
check "a missing data folder is refused" 1 "$status"

# restore: reads the whole archive first, asks (yes here), stops, swaps the data folder's contents, starts.
data="$tmp/data"
# fresh_data: the data folder of an installation in use.
fresh_data() {
    rm -rf "$data"
    mkdir -p "$data/projects/a" "$data/home/.cache"
    echo old > "$data/cutroom.sqlite"
    echo old > "$data/projects/a/timeline"
    echo old > "$data/.hidden"
}
# contents FOLDER: every name under it, and the line of each file that says which set it is from.
contents() {
    (cd "$1" && find . | LC_ALL=C sort && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 grep -a -H '^old$\|^new$')
}
mkdir -p "$tmp/source/projects/b"
echo new > "$tmp/source/cutroom.sqlite"
echo new > "$tmp/source/projects/b/timeline"
echo new > "$tmp/source/.other"
head -c 200000 /dev/urandom > "$tmp/source/projects/b/clip"
tar -C "$tmp/source" -czf "$tmp/good.tar.gz" .
fresh_data
before="$(contents "$data")"
restored="$(contents "$tmp/source")"

# A file that is not a whole backup: nothing is stopped and nothing is touched.
printf 'CUTROOM_PASSWORD=a-password-long-enough\n' > "$tmp/beside.env"
head -c 100000 "$tmp/good.tar.gz" > "$tmp/truncated.tar.gz"
tar -C "$tmp/source/projects" -czf "$tmp/unrelated.tar.gz" .
for bad in beside.env truncated.tar.gz unrelated.tar.gz; do
    fresh_data
    run ASSUME_YES=true DOCKER_PS="app running healthy" FAKE_DATA="$data" -- restore "$tmp/$bad"
    check "$bad is refused" 1 "$status"
    check "$bad: the data is untouched" "$before" "$(contents "$data")"
    check "$bad: the app is not stopped" "" "$(grep -E 'compose (stop|run|up)' <<< "$calls" || true)"
    check_contains "$bad: and says so" "nothing was changed" "$output"
done

fresh_data
run DOCKER_PS="app running healthy" FAKE_DATA="$data" -- restore "$tmp/good.tar.gz"
check "restore without an answer is cancelled" 1 "$status"
check "and leaves the data" "$before" "$(contents "$data")"
check "and the app" "" "$(grep -E 'compose (stop|run|up)' <<< "$calls" || true)"

run ASSUME_YES=true DOCKER_PS="app running healthy" FAKE_DATA="$data" -- restore "$tmp/good.tar.gz"
check "restore with yes succeeds" 0 "$status"
check "the data folder holds the backup and nothing else" "$restored" "$(contents "$data")"
check_contains "the app was stopped" "compose stop app" "$calls"
check "then starts" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"

# A failure after the stop leaves the data as it was and the app as it was.
# failed NAME VAR=VALUE...: a restore of the good backup that is made to fail.
failed() {
    local name="$1"
    shift
    fresh_data
    run ASSUME_YES=true DOCKER_PS="app running healthy" FAKE_DATA="$data" "$@" -- restore "$tmp/good.tar.gz"
    check "$name: restore fails" 1 "$status"
    check "$name: the data is as it was" "$before" "$(contents "$data")"
    check "$name: the app is started again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"
}
failed "the disk fills while unpacking" TAR_FAIL=1
failed "an old entry cannot be moved aside" MV_FAIL="$data/projects"
failed "a new entry cannot be moved in" MV_FAIL="$data/.restore-new.*/projects"
failed "interrupted while moving the old aside" MV_SIGNAL="$data/cutroom.sqlite"
failed "interrupted while moving the new in" MV_SIGNAL="$data/.restore-new.*/cutroom.sqlite"
fresh_data
run ASSUME_YES=true DOCKER_PS="app exited" FAKE_DATA="$data" TAR_FAIL=1 -- restore "$tmp/good.tar.gz"
check "a stopped app stays stopped after a failed restore" "" "$(grep 'compose up' <<< "$calls" || true)"
run ASSUME_YES=true DOCKER_PS="app running healthy" DOCKER_RUN_FAIL=1 -- restore "$tmp/good.tar.gz"
check "a container that fails fails the restore" 1 "$status"
check "and the app is started again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"

# The put-back fails as well: the app must not start on half a folder, and the previous data is not deleted.
fresh_data
run ASSUME_YES=true DOCKER_PS="app running healthy" FAKE_DATA="$data" MV_FAIL="$data/.restore-new.*/projects" \
    MV_FAIL2="$data/.restore-old.*/cutroom.sqlite" -- restore "$tmp/good.tar.gz"
check "a failed put-back fails" 1 "$status"
check "and does not start the app" "" "$(grep 'compose up' <<< "$calls" || true)"
check_contains "and says where the previous data is" "$data/.restore-old." "$output"
check "which is still there" old "$(cat "$data"/.restore-old.*/cutroom.sqlite 2> /dev/null)"

# What such a run leaves behind is not this restore's to delete.
fresh_data
mkdir "$data/.restore-old.earlier"
echo old > "$data/.restore-old.earlier/cutroom.sqlite"
run ASSUME_YES=true FAKE_DATA="$data" -- restore "$tmp/good.tar.gz"
check "a restore beside an earlier leftover succeeds" 0 "$status"
check "and keeps the leftover" old "$(cat "$data/.restore-old.earlier/cutroom.sqlite" 2> /dev/null)"

# Interrupted after the container is done: the app is not left stopped.
fresh_data
run ASSUME_YES=true DOCKER_PS="app running healthy" FAKE_DATA="$data" INTERRUPT=1 -- restore "$tmp/good.tar.gz"
check "an interrupted restore fails" 143 "$status"
check "and starts the app again" "compose up -d --wait --wait-timeout 300 --remove-orphans" "$(tail -n1 <<< "$calls")"

# A relative path is the caller's, not the project folder's.
fresh_data
status=0
output="$(cd "$tmp" && env ASSUME_YES=true FAKE_DATA="$data" bash "$project/opencutroom.sh" restore good.tar.gz 2>&1 \
    < /dev/null)" || status=$?
check "restore takes a path relative to where it is run" 0 "$status"
check "and restores that backup" "$restored" "$(contents "$data")"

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
    "build --target runtime --build-arg CLAUDE_CODE_VERSION= --tag davidamacey/opencutroom:1.2.3 --tag davidamacey/opencutroom:latest ." "$calls"

run -- help
check_contains "help lists the commands" "restore FILE" "$output"
check_contains "and push" "push [options]" "$output"
check_contains "and page" "page  " "$output"
# page is for a clone: without frontend/ it says so and stops.
run -- page
check "page without frontend/ fails" 1 "$status"
check_contains "and says why" "no frontend/ here" "$output"
run -- bogus
check "an unknown command fails" 1 "$status"

# The gate overlay binds the port to this computer, whatever CUTROOM_BIND_ADDR says.
echo "CUTROOM_BIND_ADDR=192.0.2.10" >> "$project/.env"
run -- start
check_contains "a bind address is named" "port 5673 on 192.0.2.10" "$output"
run COMPOSE_FILE=docker-compose.yml:docker-compose.gate.yml -- start
check_contains "behind the gate it is this computer only" "http://127.0.0.1:5673" "$output"
sed -i '/^CUTROOM_BIND_ADDR=/d' "$project/.env"

# The gate overlay joins this app's own gate network and no other: one shared with other apps would answer their names.
check "the gate overlay's only external network is gate_opencutroom" "gate_opencutroom" \
    "$(sed -n '/^networks:/,$s/^    name: //p' "$ROOT/docker-compose.gate.yml")"

# A server without a GPU makes preview copies too. The name must be the one the engine reads.
check "preview copies are made without a GPU, and .env can turn that off" \
    '      SCARLET_SOFTWARE_PROXIES: ${SCARLET_SOFTWARE_PROXIES:-1}' \
    "$(sed -n '/SCARLET_SOFTWARE_PROXIES/p' "$ROOT/docker-compose.yml")"
check_contains "the engine patch reads that name" "+  const softwareProxies = [\"1\", \"true\"].includes(process.env.SCARLET_SOFTWARE_PROXIES" \
    "$(cat "$ROOT"/engine/patches/*-software-preview-copies.patch)"
finish
