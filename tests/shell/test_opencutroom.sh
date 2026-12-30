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
# restore is checked by what is in the folder afterwards. INTERRUPT (1, or the program's name) then signals the script
# that called docker. With FAKE_DB set, `compose exec -T postgres` runs its command here too, with fake PostgreSQL
# programs for which that file is the database. `cutroom database move` renames the store files, as the real one does.
mv "$tmp/bin/docker" "$tmp/bin/docker.shared"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
# DOCKER_JOBS: one-off containers of an earlier command that still run; DOCKER_OWN_JOBS: this run's, left behind.
case "$*" in
    "ps "*"label=opencutroom.run="*)
        echo "$*" >> "$DOCKER_LOG"
        printf '%s\n' "${DOCKER_OWN_JOBS:-}"
        exit 0
        ;;
    "ps "*"label=opencutroom.job"*)
        echo "$*" >> "$DOCKER_LOG"
        printf '%s\n' "${DOCKER_JOBS:-}"
        exit 0
        ;;
esac
# FAKE_ORPHAN: a postgres container is there. A one-off run under settings that do not name it gets Compose's warning.
if [[ -n "${FAKE_ORPHAN:-}" && "$1 $2" == "compose run" && "${COMPOSE_IGNORE_ORPHANS:-}" != true ]] \
    && ! grep -q '^COMPOSE_FILE=.*docker-compose.postgres.yml' .env; then
    echo "WARN Found orphan containers ([x-postgres]); run this command with the --remove-orphans flag" >&2
fi
if [[ "$*" == "compose run --rm --no-deps -T "*"app cutroom database move" ]]; then
    echo "$*" >> "$DOCKER_LOG"
    # The settings the one-off container gets.
    grep '^COMPOSE_FILE=' .env > "$DOCKER_LOG.move"
    # An exit status, or `signal`: the script is told to stop while the copy runs.
    if [[ "${MOVE_FAIL:-}" == signal ]]; then
        kill -TERM "$PPID"
        exit 143
    fi
    [[ -z "${MOVE_FAIL:-}" ]] || exit "$MOVE_FAIL"
    for name in cutroom.sqlite tool_keys.sqlite; do
        [[ ! -s "$FAKE_DATA/$name" ]] || mv "$FAKE_DATA/$name" "$FAKE_DATA/$name.moved"
    done
    exit 0
fi
if [[ "$1 $2 $3 $4" == "compose exec -T postgres" && -n "${FAKE_DB:-}" ]]; then
    echo "$*" >> "$DOCKER_LOG"
    shift 4
    PATH="$FAKE_PG_BIN:$PATH" exec "$@"
fi
if [[ "$1 $2" == "compose run" && -n "${FAKE_DATA:-}" ]]; then
    echo "$*" >> "$DOCKER_LOG.runs"
    while [[ "$1" != --entrypoint ]]; do shift; done
    program="$2"
    shift 3
    # Behind tini: `-g -- program`.
    if [[ "$program" == tini ]]; then
        program="$3"
        shift 3
    fi
    echo "compose run $program" >> "$DOCKER_LOG"
    args=()
    # The folder /data, not the /data in /database.dump.
    for arg in "$@"; do args+=("$(sed -E "s#/data(/|;| |\$)#$FAKE_DATA\1#g" <<< "$arg")"); done
    status=0
    PATH="$FAKE_CONTAINER_BIN:$PATH" "$program" "${args[@]}" || status=$?
    [[ "${INTERRUPT:-}" != 1 && "${INTERRUPT:-}" != "$program" ]] || kill -TERM "$PPID"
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
    : > "$DOCKER_LOG.runs"
    status=0
    output="$(env "${vars[@]}" bash "$project/opencutroom.sh" "$@" 2>&1 < /dev/null)" || status=$?
    calls="$(grep -vE '^(info|compose version( --short)?)$|^ps --filter ' "$DOCKER_LOG" || true)"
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
check_contains "tar runs in the image behind an init, without scratch and downloaded models" \
    "--entrypoint tini app -g -- tar -C /data --exclude=./tmp --exclude=./home/.cache --exclude=./.restore-* --exclude=./library/models -czf - ." "$calls"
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
check "on SQLite it names no database volume" "" "$(grep pgdata <<< "$output" || true)"
run -- clean
check_contains "clean is limited to this instance" "label=com.docker.compose.project=opencutroom" "$calls"

# An install that keeps its own data in PostgreSQL (docs/design/15_postgresql_plan.md §6 and §7).
export FAKE_PG_BIN="$tmp/pg-bin"
mkdir -p "$FAKE_PG_BIN"
printf '#!/bin/bash\n[[ -z "${DUMP_FAIL:-}" ]] || { echo partial; exit 1; }\ncat "$FAKE_DB"\n' > "$FAKE_PG_BIN/pg_dump"
# DB_DOWN: the server does not answer.
printf '#!/bin/bash\necho "pg_isready $*" >> "$DOCKER_LOG"\n[[ -z "${DB_DOWN:-}" ]]\n' > "$FAKE_PG_BIN/pg_isready"
cat > "$FAKE_PG_BIN/pg_restore" << 'FAKE'
#!/bin/bash
out=""
while (($#)); do
    [[ $1 != -f ]] || out="$2"
    shift
done
dump="$(cat)"
[[ "$dump" == PGDMP* ]] || { echo "pg_restore: error: not a valid archive" >&2; exit 1; }
[[ "$out" == /dev/null ]] || printf '%s\n' "$dump" > "$out"
FAKE
# psql applies the file it is given to the database; PSQL_FAIL names text whose load fails, changing nothing.
cat > "$FAKE_PG_BIN/psql" << 'FAKE'
#!/bin/bash
echo "psql $*" >> "$DOCKER_LOG"
[[ -z "${DB_DOWN:-}" ]] || exit 2
# The question whether a table holds rows: FAKE_ROWS (t or f); ROWS_FAIL: it cannot be asked.
if [[ "$*" == *pg_tables* ]]; then
    [[ -z "${ROWS_FAIL:-}" ]] || exit 2
    echo "${FAKE_ROWS:-f}"
    exit 0
fi
file=""
while (($#)); do
    [[ $1 != -f ]] || file="$2"
    shift
done
[[ -n "$file" ]] || exit 0
[[ -z "${PSQL_FAIL:-}" ]] || ! grep -q "$PSQL_FAIL" "$file" || exit 3
cp "$file" "$FAKE_DB"
FAKE
chmod +x "$FAKE_PG_BIN"/*
db_file="$tmp/db"
running=$'app running healthy\npostgres running healthy'
start_app="compose up -d --wait --wait-timeout 300 --remove-orphans"
start_database="compose up -d --wait --wait-timeout 300 postgres"
database() { printf 'PGDMP %s\n' "$1" > "$db_file"; }
# line_of TEXT: the number of the first docker call that holds it.
line_of() { grep -n -m1 -e "$1" <<< "$calls" | cut -d: -f1; }
# in_order TEXT...: yes when every one is called, in that order.
in_order() {
    local text line last=0
    for text in "$@"; do
        line="$(line_of "$text")"
        if ((${line:-0} <= last)); then
            echo "no: $text"
            return
        fi
        last="$line"
    done
    echo yes
}
# run_pg VAR=VALUE... -- ARGS...: a run with the fake container folder and database.
run_pg() { run FAKE_DATA="$data" FAKE_DB="$db_file" "$@"; }
pg_install() {
    set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.postgres.yml "$project/.env"
    mkdir -p "$project/secrets"
    echo not-to-be-printed > "$project/secrets/db_password"
    rm -rf "$project/backups"
    database old
}
pg_data() {
    rm -rf "$data"
    mkdir -p "$data/projects/a"
    echo old > "$data/projects/a/timeline"
    echo old > "$data/.hidden"
}
pg_install
pg_data

run_pg DOCKER_PS="$running" -- backup
check "a backup on PostgreSQL succeeds" 0 "$status"
archive="$(ls "$project"/backups/opencutroom_*.tar.gz)"
check "the archive holds the database" "PGDMP old" "$(tar -xzOf "$archive" ./database.dump 2> /dev/null || true)"
check "and the data folder" old "$(tar -xzOf "$archive" ./projects/a/timeline)"
check "only the app's schema is dumped" yes "$([[ "$calls" == *"exec -T postgres pg_dump -Fc --schema=cutroom"* ]] && echo yes)"
check "with the app stopped, so both have one age" yes \
    "$(in_order "compose stop app" "pg_dump" "compose run tar" "$start_app")"
check "no dump stays in the data folder" no "$([[ -e "$data/database.dump" ]] && echo yes || echo no)"
check "a running database is left running" "" "$(grep 'compose stop postgres' <<< "$calls" || true)"
check "the password is not printed" "" "$(grep not-to-be-printed <<< "$output$calls" || true)"

rm -rf "$project/backups"
run_pg DOCKER_PS="app exited" -- backup
check "a backup of a stopped install succeeds" 0 "$status"
check "the database is started for it and stopped again" yes \
    "$(in_order "$start_database" "pg_dump" "compose stop postgres")"
check "the app stays stopped" "" "$(grep -x "$start_app" <<< "$calls" || true)"

rm -rf "$project/backups"
run_pg DOCKER_PS="$running" DUMP_FAIL=1 -- backup
check "a database that cannot be dumped fails the backup" 1 "$status"
check "no archive" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
check "no half dump" no "$([[ -e "$data/database.dump" ]] && echo yes || echo no)"
check "and the app is started again" "$start_app" "$(tail -n1 <<< "$calls")"

# restore on PostgreSQL: the whole archive and its dump are read first, then database and data change together.
mkdir -p "$tmp/pg-source/projects/b"
echo new > "$tmp/pg-source/projects/b/timeline"
echo new > "$tmp/pg-source/.other"
pg_restored="$(contents "$tmp/pg-source")"
echo "PGDMP new" > "$tmp/pg-source/database.dump"
tar -C "$tmp/pg-source" -czf "$tmp/pg.tar.gz" .
echo garbage > "$tmp/pg-source/database.dump"
tar -C "$tmp/pg-source" -czf "$tmp/bad-dump.tar.gz" .
pg_install
pg_data
pg_before="$(contents "$data")"
# unchanged NAME: the database and the data folder are as they were, and no way-back dump is left.
unchanged() {
    check "$1: the data is as it was" "$pg_before" "$(contents "$data")"
    check "$1: the database is as it was" "PGDMP old" "$(cat "$db_file")"
    check "$1: no dump is left behind" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
}

run_pg ASSUME_YES=true DOCKER_PS="$running" -- restore "$tmp/good.tar.gz"
check "a SQLite backup is refused on PostgreSQL" 1 "$status"
check_contains "naming the setting that fits it" "docker-compose.postgres.yml" "$output"
check "the app is not stopped" "" "$(grep -E 'compose (stop|run)' <<< "$calls" || true)"
unchanged "a SQLite backup"
run_pg ASSUME_YES=true DOCKER_PS="$running" -- restore "$tmp/bad-dump.tar.gz"
check "a backup with a broken dump is refused" 1 "$status"
check_contains "nothing changed" "nothing was changed" "$output"
check "before the app is stopped" "" "$(grep -E 'compose (stop|run)' <<< "$calls" || true)"
unchanged "a broken dump"
set_env_value COMPOSE_FILE docker-compose.yml "$project/.env"
run_pg ASSUME_YES=true DOCKER_PS="$running" -- restore "$tmp/pg.tar.gz"
check "a PostgreSQL backup is refused on SQLite" 1 "$status"
check_contains "naming the setting that fits it" "docker-compose.postgres.yml" "$output"
unchanged "a PostgreSQL backup on SQLite"
pg_install

run_pg DOCKER_PS="$running" -- restore "$tmp/pg.tar.gz"
check "a restore without an answer is cancelled" 1 "$status"
unchanged "cancelled"

run_pg ASSUME_YES=true DOCKER_PS="$running" -- restore "$tmp/pg.tar.gz"
check "restore on PostgreSQL succeeds" 0 "$status"
check "the database is the backup's" "PGDMP new" "$(cat "$db_file")"
check "the data folder is the backup's, without the dump" "$pg_restored" "$(contents "$data")"
check "the way-back dump is removed" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
check "the dump is read before the app stops, and the database replaced before the data" yes \
    "$(in_order "pg_restore -f /dev/null" "compose stop app" "pg_dump" "single-transaction" "compose run bash" "$start_app")"
load="$(grep -m1 '^psql .*single-transaction' <<< "$calls")"
check_contains "the schema is replaced in one transaction" "--single-transaction" "$load"
check_contains "which a failing statement rolls back" "ON_ERROR_STOP=1" "$load"
check_contains "dropping the old schema inside it" "-c DROP SCHEMA IF EXISTS cutroom CASCADE -f " "$load"
check "the password is not printed" "" "$(grep not-to-be-printed <<< "$output$calls" || true)"

# pg_failed NAME VAR=VALUE...: a restore that is made to fail leaves the install as it was.
pg_failed() {
    local name="$1"
    shift
    pg_install
    pg_data
    run_pg ASSUME_YES=true DOCKER_PS="$running" "$@" -- restore "$tmp/pg.tar.gz"
    check "$name: restore fails" yes "$( ((status != 0)) && echo yes)"
    unchanged "$name"
    check "$name: the app is started again" "$start_app" "$(tail -n1 <<< "$calls")"
}
pg_failed "no way back can be made" DUMP_FAIL=1
pg_failed "the dump does not load" PSQL_FAIL=new
pg_failed "the disk fills while unpacking" TAR_FAIL=1
pg_failed "a new entry cannot be moved in" MV_FAIL="$data/.restore-new.*/projects"
pg_failed "interrupted while moving the old aside" MV_SIGNAL="$data/projects"

# Interrupted once the data folder has changed: the database that goes with it stays.
pg_install
pg_data
run_pg ASSUME_YES=true DOCKER_PS="$running" INTERRUPT=bash -- restore "$tmp/pg.tar.gz"
check "an interrupted restore fails" 143 "$status"
check "after the swap: the database is the backup's" "PGDMP new" "$(cat "$db_file")"
check "after the swap: so is the data folder, without the dump" "$pg_restored" "$(contents "$data")"
check "after the swap: the app is started" "$start_app" "$(tail -n1 <<< "$calls")"

# Half a data folder: the database of the previous data goes back, and the app stays stopped.
pg_install
pg_data
run_pg ASSUME_YES=true DOCKER_PS="$running" MV_FAIL="$data/.restore-new.*/projects" \
    MV_FAIL2="$data/.restore-old.*/.hidden" -- restore "$tmp/pg.tar.gz"
check "a half replaced folder fails" 1 "$status"
check "the previous database is back" "PGDMP old" "$(cat "$db_file")"
check "and the app stays stopped" "" "$(grep -x "$start_app" <<< "$calls" || true)"
# The database cannot be put back: its dump is kept and named, and the app does not start on a mixed install.
pg_install
pg_data
run_pg ASSUME_YES=true DOCKER_PS="$running" MV_FAIL="$data/.restore-new.*/projects" PSQL_FAIL=old \
    -- restore "$tmp/pg.tar.gz"
check "a database that cannot be put back fails" 1 "$status"
kept="$(ls "$project"/backups/ 2> /dev/null || true)"
check "its dump is kept" "PGDMP old" "$(cat "$project/backups/$kept" 2> /dev/null || true)"
check_contains "and named" "backups/$kept" "$output"
check "private" 600 "$(stat -c %a "$project/backups/$kept" 2> /dev/null)"
check "the app stays stopped" "" "$(grep -x "$start_app" <<< "$calls" || true)"

pg_install
run ASSUME_YES=true -- purge
check "purge removes the containers and no volume" "compose down --remove-orphans" "$calls"
check_contains "and names the volume it keeps" "opencutroom_pgdata" "$output"
rm "$project/secrets/db_password"
run -- start
check "a PostgreSQL install without its password file does not start" "1 " "$status $calls"
check_contains "and says what makes it" "./setup-opencutroom.sh" "$output"

# database move and undo-move.
sqlite_install() {
    set_env_value COMPOSE_FILE docker-compose.yml "$project/.env"
    rm -rf "$project/secrets" "$project/backups" "$data"
    mkdir -p "$data/projects"
    echo old > "$data/cutroom.sqlite"
    echo old > "$data/tool_keys.sqlite"
}
files() { get_env_value COMPOSE_FILE "$project/.env"; }
present() { (cd "$data" && ls | LC_ALL=C sort | paste -sd ' ' -); }
moved="cutroom.sqlite.moved projects tool_keys.sqlite.moved"
unmoved="cutroom.sqlite projects tool_keys.sqlite"

sqlite_install
run_pg DOCKER_PS="app running healthy" -- database move
check "a move succeeds" 0 "$status"
check "the store files are renamed" "$moved" "$(present)"
check "PostgreSQL is in COMPOSE_FILE" docker-compose.yml:docker-compose.postgres.yml "$(files)"
made="$(cat "$project/secrets/db_password" 2> /dev/null || true)"
check "with a database password" yes "$([[ "$made" =~ ^[0-9a-f]{48}$ ]] && echo yes)"
check "which is not printed or passed to docker" "" "$([[ -z "$made" ]] || grep -F "$made" <<< "$output$calls" || true)"
check "the database is up, the app stopped and backed up before the copy, and started after it" yes \
    "$(in_order "$start_database" "compose stop app" "compose run tar" "app cutroom database move" "$start_app")"
check "the copy runs with the database settings" \
    "COMPOSE_FILE=docker-compose.yml:docker-compose.postgres.yml" "$(cat "$DOCKER_LOG.move")"
archive="$(ls "$project"/backups/opencutroom_*.tar.gz 2> /dev/null || true)"
check "the backup holds the SQLite store" old "$(tar -xzOf "$archive" ./cutroom.sqlite 2> /dev/null || true)"

run_pg DOCKER_PS="$running" -- database move
check "moving a moved install again does nothing" 0 "$status"
check_contains "and says so" "already" "$output"
check "without stopping the app" "" "$(grep 'compose stop' <<< "$calls" || true)"

sqlite_install
run_pg DOCKER_PS="app running healthy" MOVE_FAIL=1 -- database move
check "a refused copy fails the move" 1 "$status"
check "COMPOSE_FILE is as it was" docker-compose.yml "$(files)"
check "the store is as it was" "$unmoved" "$(present)"
check "and the app is started on it again" "$start_app" "$(tail -n1 <<< "$calls")"

# The command exits 1 when nothing was moved. Any other end may have reached the database (an unconfirmed commit, a
# file that could not be renamed, a kill): SQLite must not take new rows then, so the app stays stopped.
for ending in 3 137 signal; do
    sqlite_install
    run_pg DOCKER_PS="app running healthy" MOVE_FAIL="$ending" -- database move
    check "a move ending in $ending fails" yes "$([[ "$status" != 0 ]] && echo yes)"
    check "  PostgreSQL stays in COMPOSE_FILE" docker-compose.yml:docker-compose.postgres.yml "$(files)"
    check "  the app is not started" "" "$(grep -xF "$start_app" <<< "$calls" || true)"
    check_contains "  and it says to run it again" "database move again" "$output"
done

# What a move and a backup leave in the data folder holds the keys, like the stores themselves.
for name in cutroom.sqlite.moved tool_keys.sqlite.moved database.dump; do
    check "the assistant may not read /data/$name" "1 1" \
        "$(grep -cF "\"Read(//data/$name)\"" "$ROOT/docker/claude-managed-settings.json") \
$(grep -cF "{ \"path\": \"/data/$name\", \"mode\": \"deny\" }" "$ROOT/docker/claude-managed-settings.json")"
done

# COMPOSE_FILE already names PostgreSQL but the store was not moved (the app refuses to start on that): move it.
sqlite_install
pg_install
echo old > "$data/cutroom.sqlite"
run_pg DOCKER_PS="app exited" -- database move
check "an install the app refuses to start is moved" "0 cutroom.sqlite.moved tool_keys.sqlite.moved" \
    "$status $(cd "$data" && echo *.moved)"
check "and started" "$start_app" "$(tail -n1 <<< "$calls")"

sqlite_install
run_pg DOCKER_PS="app running healthy" COMPOSE_FILE=docker-compose.yml -- database move
check "a COMPOSE_FILE from the shell is refused" "1 $unmoved" "$status $(present)"
check_contains "and named" "unset COMPOSE_FILE" "$output"
sqlite_install
run_pg DOCKER_PS="app running healthy" -- database sideways
check "an unknown database command is refused" 1 "$status"
check_contains "with the two there are" "database move" "$output"
# The rename happened but .env was changed back by hand: starting would show an empty store.
sqlite_install
mv "$data/cutroom.sqlite" "$data/cutroom.sqlite.moved"
rm "$data/tool_keys.sqlite"
run_pg DOCKER_PS="app running healthy" -- database move
check "a moved store with no PostgreSQL in COMPOSE_FILE is refused" 1 "$status"
check_contains "and says how to use it" "docker-compose.postgres.yml" "$output"
check_contains "or to go back" "database undo-move" "$output"

sqlite_install
run_pg DOCKER_PS="app running healthy" -- database undo-move
check "there is nothing to undo on an install that never moved" 1 "$status"
check "and nothing is stopped" "" "$(grep 'compose stop' <<< "$calls" || true)"
# as_moved: an install after a move, with the empty file an earlier start can leave.
as_moved() {
    sqlite_install
    pg_install
    set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.postgres.yml:docker-compose.suite-db.yml \
        "$project/.env"
    mv "$data/cutroom.sqlite" "$data/cutroom.sqlite.moved"
    mv "$data/tool_keys.sqlite" "$data/tool_keys.sqlite.moved"
    : > "$data/cutroom.sqlite"
}
as_moved
run_pg DOCKER_PS="$running" -- database undo-move
check "undo-move without an answer is cancelled" 1 "$status"
check_contains "after saying what is lost" "lost" "$output"
check "nothing is renamed" "cutroom.sqlite cutroom.sqlite.moved projects tool_keys.sqlite.moved" "$(present)"
run_pg ASSUME_YES=true DOCKER_PS="$running" -- database undo-move
check "undo-move succeeds" 0 "$status"
check "the store files have their names again" "$unmoved" "$(present)"
check "with their rows" old "$(cat "$data/cutroom.sqlite")"
check "the database files leave COMPOSE_FILE" docker-compose.yml "$(files)"
check "the app stops before the rename and starts after" yes \
    "$(in_order "compose stop app" "compose run bash" "$start_app")"
check_contains "the volume that is kept is named" "opencutroom_pgdata" "$output"
as_moved
echo newer > "$data/cutroom.sqlite"
run_pg ASSUME_YES=true DOCKER_PS="$running" -- database undo-move
check "a store written since the move is not overwritten" "1 newer" "$status $(cat "$data/cutroom.sqlite")"
# A move's one-off container outlives a killed script, commits and renames: running the command again starts the app.
sqlite_install
pg_install
echo old > "$data/cutroom.sqlite.moved"
rm -f "${data:?}/cutroom.sqlite" "${data:?}/tool_keys.sqlite"
run_pg DOCKER_PS="app exited" -- database move
check "a rerun after the orphaned move ended succeeds" 0 "$status"
check "and starts the app, waiting for health" "$start_app" "$(tail -n1 <<< "$calls")"
check_contains "and says so" "Starting the app" "$output"
run_pg DOCKER_PS="app exited" DOCKER_UP_FAIL=1 -- database move
check "an app that does not start then fails the command" 1 "$status"

# While an earlier command's one-off container still works, nothing is touched.
job="opencutroom-app-run-1a2b (database move)"
for command in "database move" "database undo-move" backup "restore $tmp/good.tar.gz" start stop restart purge; do
    sqlite_install
    read -ra words <<< "$command"
    run_pg ASSUME_YES=true DOCKER_PS="app exited" DOCKER_JOBS="$job" -- "${words[@]}"
    name="${command%% /*}"
    check "$name: refused while an earlier one-off runs" 1 "$status"
    check_contains "$name: naming it" "$job" "$output"
    check_contains "$name: and saying to wait and run again" "Wait until it has ended, then run this again" "$output"
    check "$name: nothing is stopped, run or started" "" "$(grep -E 'compose (stop|down|run|up|exec)' <<< "$calls" || true)"
done
check_contains "the look is for this project's one-off containers" \
    "ps --filter label=com.docker.compose.project=opencutroom --filter label=opencutroom.job" "$(cat "$DOCKER_LOG")"
# Every one-off container says which command it works for.
sqlite_install
run_pg DOCKER_PS="app running healthy" -- database move
runs="$(
    cat "$DOCKER_LOG.runs"
    grep '^compose run .*cutroom database move' "$DOCKER_LOG"
)"
check "there are one-offs" yes "$([[ -n "$runs" ]] && echo yes)"
check "every one-off of a move is labelled with it" "" \
    "$(grep -v -- '--label opencutroom.job=database move --label opencutroom.run=' <<< "$runs" || true)"

# An interrupt reaches the program in the one-off container (tini is process 1), and one left behind is stopped.
rm -rf "${project:?}/backups"
run_pg DOCKER_PS="app running healthy" DOCKER_OWN_JOBS=left1 INTERRUPT=tar -- backup
check "an interrupted backup fails (one-off left behind)" 143 "$status"
check_contains "tar is not process 1" "--entrypoint tini app -g -- tar -C /data" "$(cat "$DOCKER_LOG.runs")"
check_contains "its container is stopped" "stop -t 60 left1" "$calls"
check "before the app is started again" yes "$(in_order "stop -t 60 left1" "$start_app")"
rm -rf "${project:?}/backups"
run_pg DOCKER_PS="app running healthy" DOCKER_OWN_JOBS=left1 -- backup
check "a backup that ends by itself stops no container" "" "$(grep -x 'stop -t 60 left1' <<< "$calls" || true)"

# A postgres container from before must not draw Compose's advice to remove it (--remove-orphans).
sqlite_install
run_pg DOCKER_PS="app running healthy" FAKE_ORPHAN=1 -- database move
check "a move beside an existing database container succeeds" 0 "$status"
check "and prints no advice to remove it" "" "$(grep -i 'orphan' <<< "$output" || true)"

# A database that holds other data is found before the app is stopped.
refused_early() {
    check "$1: refused" 1 "$status"
    check "$1: the app is not stopped" "" "$(grep -E 'compose stop app' <<< "$calls" || true)"
    check "$1: no backup is made" "" "$(ls "$project"/backups/ 2> /dev/null || true)"
    check "$1: the store is as it was" "$unmoved" "$(present)"
    check_contains "$1: and says so" "nothing was changed" "$output"
}
sqlite_install
run_pg DOCKER_PS="app running healthy" FAKE_ROWS=t -- database move
refused_early "our own database with rows"
check_contains "naming the volume to delete" \
    "docker rm -f opencutroom-postgres && docker volume rm opencutroom_pgdata" "$output"
check "and no schema command" "" "$(grep 'DROP SCHEMA' <<< "$output" || true)"
check "the database it started is stopped again" yes \
    "$(in_order "$start_database" "pg_tables" "compose stop postgres")"
check "COMPOSE_FILE is as it was" docker-compose.yml "$(files)"
# The suite's server, set in .env before the move while the app still runs on SQLite.
sqlite_install
pg_install
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.postgres.yml:docker-compose.suite-db.yml "$project/.env"
echo old > "$data/cutroom.sqlite"
echo old > "$data/tool_keys.sqlite"
rm -rf "${data:?}/.hidden" "${data:?}/projects/a"
run_pg DOCKER_PS="app running healthy" FAKE_ROWS=t -- database move
refused_early "the suite's database with rows"
check_contains "naming the schema to drop" \
    "docker compose exec postgres psql -c 'DROP SCHEMA cutroom CASCADE'" "$output"
check "and no volume" "" "$(grep 'docker volume rm' <<< "$output" || true)"
sqlite_install
run_pg DOCKER_PS="app running healthy" ROWS_FAIL=1 -- database move
refused_early "a database that cannot be asked"
# A move that was cut off left its rows and PostgreSQL in COMPOSE_FILE, and the app down: the copy compares them.
sqlite_install
pg_install
echo old > "$data/cutroom.sqlite"
run_pg DOCKER_PS="app exited" FAKE_ROWS=t -- database move
check "a cut-off move is finished although the database has rows" 0 "$status"
check_contains "by the copy" "app cutroom database move" "$calls"
# The binary's own refusal names the same fix.
sqlite_install
run_pg DOCKER_PS="app running healthy" MOVE_FAIL=1 -- database move
check_contains "a refused copy names the same fix" \
    "docker rm -f opencutroom-postgres && docker volume rm opencutroom_pgdata" "$output"

# health: a database that does not answer is not healthy, whatever the app's own liveness check says.
pg_install
run_pg DOCKER_PS="$running" -- health
check "a healthy app and database" 0 "$status"
check_contains "our own server is asked with pg_isready" "pg_isready" "$calls"
run_pg DOCKER_PS="$running" DB_DOWN=1 -- health
check "a database that is down is not healthy" 1 "$status"
check_contains "and is named" "database: unreachable" "$output"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.postgres.yml:docker-compose.suite-db.yml "$project/.env"
run_pg DOCKER_PS="$running" -- health
check "the suite's server answers" 0 "$status"
check_contains "asked with a query" "psql -w -XAtc select 1" "$calls"
run_pg DOCKER_PS="$running" DB_DOWN=1 -- health
check "the suite's server down is not healthy" 1 "$status"
check_contains "and is named too" "database: unreachable" "$output"

# Downloaded models (data/library/models) are not in a backup, and a restore keeps the install's own.
sqlite_install
mkdir -p "$data/library/models/sub" "$data/library/projects"
echo mine > "$data/library/models/sub/weights"
echo old > "$data/library/projects/p"
run_pg DOCKER_PS="app running healthy" -- backup
check "a backup with models succeeds" 0 "$status"
check_contains "the free-space check leaves them out too" "--exclude=/data/library/models" \
    "$(grep -- ' du ' "$DOCKER_LOG.runs" || true)"
listing="$(tar -tzf "$project"/backups/opencutroom_*.tar.gz)"
check "it holds the library" 1 "$(grep -cx './library/projects/p' <<< "$listing")"
check "but no models" "" "$(grep 'library/models' <<< "$listing" || true)"
cp "$project"/backups/opencutroom_*.tar.gz "$tmp/no-models.tar.gz"
echo newer > "$data/library/projects/p"
run_pg ASSUME_YES=true DOCKER_PS="app running healthy" -- restore "$tmp/no-models.tar.gz"
check "a restore beside models succeeds" 0 "$status"
check "the data is the backup's" old "$(cat "$data/library/projects/p")"
check "and the models are kept" mine "$(cat "$data/library/models/sub/weights" 2> /dev/null)"
check "nothing of the swap is left" "" "$(cd "$data" && ls -d .restore-* 2> /dev/null || true)"
# A backup without any library folder.
run_pg ASSUME_YES=true DOCKER_PS="app running healthy" -- restore "$tmp/good.tar.gz"
check "models are kept when the backup has no library" mine "$(cat "$data/library/models/sub/weights" 2> /dev/null)"
# A backup of an earlier release holds models: the install's win, and what it lacks comes from the backup.
mkdir -p "$tmp/with-models/library/models/sub" "$tmp/with-models/library/models/extra"
echo theirs > "$tmp/with-models/library/models/sub/weights"
echo theirs > "$tmp/with-models/library/models/extra/weights"
echo new > "$tmp/with-models/cutroom.sqlite"
tar -C "$tmp/with-models" -czf "$tmp/with-models.tar.gz" .
run_pg ASSUME_YES=true DOCKER_PS="app running healthy" -- restore "$tmp/with-models.tar.gz"
check "an older backup with models restores" 0 "$status"
check "the install's model wins" mine "$(cat "$data/library/models/sub/weights" 2> /dev/null)"
check "a model only the backup has arrives" theirs "$(cat "$data/library/models/extra/weights" 2> /dev/null)"
rm -rf "${data:?}/library"
run_pg ASSUME_YES=true DOCKER_PS="app running healthy" -- restore "$tmp/with-models.tar.gz"
check "an install without models takes the backup's" theirs "$(cat "$data/library/models/sub/weights" 2> /dev/null)"
# A restore that fails leaves the models where they were.
echo mine > "$data/library/models/sub/weights"
run_pg ASSUME_YES=true DOCKER_PS="app running healthy" MV_FAIL="$data/.restore-new.*/cutroom.sqlite" \
    -- restore "$tmp/no-models.tar.gz"
check "a failed restore with models fails" 1 "$status"
check "and leaves them" mine "$(cat "$data/library/models/sub/weights" 2> /dev/null)"
# The models cannot be moved across: they stay in the previous data's folder, which is then kept and named.
run_pg ASSUME_YES=true DOCKER_PS="app running healthy" MV_FAIL="$data/.restore-old.*/library/models/*" \
    -- restore "$tmp/no-models.tar.gz"
check "a restore that cannot move the models still restores" 0 "$status"
check_contains "and says where they are" "$data/.restore-old." "$output"
check "they are still there" mine "$(cat "$data"/.restore-old.*/library/models/sub/weights 2> /dev/null)"

rm -rf "$project/secrets" "$project/backups" "$data"
mkdir -p "$data"
set_env_value COMPOSE_FILE docker-compose.yml "$project/.env"

# What the database files give Docker. scripts/compose_config.sh renders every combination with the real Compose.
pg="$(cat "$ROOT/docker-compose.postgres.yml" 2> /dev/null || true)"
suite_db="$(cat "$ROOT/docker-compose.suite-db.yml" 2> /dev/null || true)"
check "the database image is pinned by digest" \
    "    image: postgres:18.7-trixie@sha256:6ffe8a1f493d046f17c6ba72238347d9b9c63bf90d1dd385ecee394942eaf8bc" \
    "$(grep 'image: postgres' <<< "$pg" || true)"
for line in "    read_only: true" "    cap_drop: [ALL]" "    cap_add: [CHOWN, DAC_OVERRIDE, FOWNER, SETGID, SETUID]" \
    '    security_opt: ["no-new-privileges:true"]' '      - ${CUTROOM_DB_DIR:-pgdata}:/var/lib/postgresql' "    internal: true" \
    "    file: ./secrets/db_password" \
    "      CUTROOM_DB_PASSWORD_FILE: /run/secrets/db_password" \
    "      POSTGRES_PASSWORD_FILE: /run/secrets/db_password" "        condition: service_healthy"; do
    check "the overlay has [$line]" "$line" "$(grep -m1 -xF -- "$line" <<< "$pg" || true)"
done
# The app also joins other stacks' networks, where another database may answer to the service name `postgres`.
check "the app asks for our database by the name that is its alone" \
    "$(sed -n 's/^ *container_name: //p' <<< "$pg")" "$(sed -n 's/^ *CUTROOM_DB_HOST: //p' <<< "$pg")"
check_contains "with a memory limit" "mem_limit:" "$pg"
check_contains "and a health check over TCP" '"pg_isready", "-h", "127.0.0.1"' "$pg"
check "and no host port" "" "$(grep -E '^ *ports:' <<< "$pg$suite_db" || true)"
check "no database password in any compose file" "" \
    "$(grep -hE '(CUTROOM_DB|POSTGRES)_PASSWORD:|PGPASSWORD:' "$ROOT"/docker-compose*.yml || true)"
check_contains "the suite's server replaces ours" "CUTROOM_DB_HOST: suite-postgres" "$suite_db"
check_contains "and no data volume stays" "volumes: !reset []" "$suite_db"
check_contains "and its idle client stops at once, not after the server's grace" "init: true" "$suite_db"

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
check_contains "and the database move" "database move" "$output"
check_contains "and the way back" "database undo-move" "$output"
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
