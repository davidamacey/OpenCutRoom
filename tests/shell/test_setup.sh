#!/bin/bash
# setup-opencutroom.sh on a copy of the project, and as the one-liner from a file:// base: a fake docker, no
# network, no prompts.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=scripts/common.sh
source "$ROOT/scripts/common.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
# Nothing is run from the checkout, so a script that loses its own folder cannot write into it.
cd "$tmp"
export DOCKER_LOG="$tmp/docker.log"
# No Claude Code from this computer: check_claude would find it. The tests that want one put a fake on PATH.
PATH="$(tr ':' '\n' <<< "$PATH" | while read -r dir; do [[ -x "$dir/claude" ]] || printf '%s:' "$dir"; done)"
PATH="${PATH%:}"
fake_docker "$tmp/bin"
# Images: `compose config --images` names the app's, `image inspect` finds those in $DOCKER_IMAGES, and `compose pull`
# fails when DOCKER_PULL_FAIL is set. Everything else is the shared fake's.
mv "$tmp/bin/docker" "$tmp/bin/docker.shared"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
case "$*" in
    "compose config --images app") echo "davidamacey/opencutroom:${VERSION:-dev}" ;;
    "volume ls "*) printf '%s\n' ${DOCKER_VOLUMES:-} ;;
    "image inspect "*) [[ " ${DOCKER_IMAGES:-} " == *" $3 "* ]] ;;
    "compose build") echo "$*" >> "$DOCKER_LOG" && echo "${VERSION:-}" > "$DOCKER_LOG.version" ;;
    "compose pull app") echo "$*" >> "$DOCKER_LOG" && [[ -z "${DOCKER_PULL_FAIL:-}" ]] ;;
    *) exec "${0%/*}/docker.shared" "$@" ;;
esac
FAKE
chmod +x "$tmp/bin/docker"
project="$tmp/project"
project_copy "$project"
# A clone has the sources; the one-liner's install does not.
: > "$project/Dockerfile"
env_file="$project/.env"
version="$(cat "$ROOT/VERSION")"

# Nothing of the developer's own settings reaches the runs.
unset COMPOSE_FILE COMPOSE_PROJECT_NAME CUTROOM_PASSWORD CUTROOM_PASSWORD_FILE CUTROOM_DATA_DIR CUTROOM_MEDIA_DIR \
    CUTROOM_SUITE_NETWORK CUTROOM_GPU NO_GPU DOCKER_NETWORKS MIN_FREE_GB DOCKER_IMAGES DOCKER_PULL_FAIL VERSION \
    OPENCUTROOM_DIR OPENCUTROOM_RAW_BASE CUTROOM_PORT CUTROOM_BIND_ADDR RUST_LOG ANTHROPIC_API_KEY DOCKER_VOLUMES

# setup [VAR=VALUE...] -- [OPTIONS...]: a run with --yes; sets $status and $output (stdout and stderr).
setup() {
    local vars=()
    while [[ "$1" != -- ]]; do
        vars+=("$1")
        shift
    done
    shift
    : > "$DOCKER_LOG"
    status=0
    output="$(env "${vars[@]}" bash "$project/setup-opencutroom.sh" --yes "$@" 2>&1 < /dev/null)" || status=$?
}

files() {
    get_env_value COMPOSE_FILE "$env_file"
}

# A first run with only the defaults.
setup NO_GPU=1 -- --env-only
check "a first run succeeds" 0 "$status"
check ".env is private" 600 "$(stat -c %a "$env_file")"
password="$(get_env_value CUTROOM_PASSWORD "$env_file")"
check "a password is generated" yes "$([[ "$password" =~ ^[0-9a-f]{48}$ ]] && echo yes)"
check "the password is not printed" "" "$(grep -F "$password" <<< "$output" || true)"
check_contains "setup says where it is" "CUTROOM_PASSWORD" "$output"
check "the data folder defaults to ./data" "$project/data" "$(get_env_value CUTROOM_DATA_DIR "$env_file")"
check "the media folder defaults to ./media" "$project/media" "$(get_env_value CUTROOM_MEDIA_DIR "$env_file")"
check "the data folder is made private" 700 "$(stat -c %a "$project/data")"
check "the media folder is made" yes "$([[ -d "$project/media" ]] && echo yes)"
check "a new .env uses the published image and PostgreSQL" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
db_password="$(cat "$project/secrets/db_password" 2> /dev/null || true)"
check "with a generated database password" yes "$([[ "$db_password" =~ ^[0-9a-f]{48}$ ]] && echo yes)"
check "which is not the sign-in password" yes "$([[ "$db_password" != "$password" ]] && echo yes)"
check "and is not printed" "" "$(grep -F "$db_password" <<< "$output" || true)"
# The folder keeps other users out; the file is readable by the containers' users, who are not this one.
check "in a private folder" 700 "$(stat -c %a "$project/secrets" 2> /dev/null)"
check "that the containers' users can read" 644 "$(stat -c %a "$project/secrets/db_password" 2> /dev/null)"
check "and it is not in .env" "" "$(grep -F "$db_password" "$env_file" || true)"
check "--env-only needs no Docker" "" "$(cat "$DOCKER_LOG")"
if [[ "$(id -u)" != 1000 && "$(id -u)" != 0 ]]; then
    check_contains "a folder not owned by user 1000 gets the fix" "install -d -o 1000" "$output"
fi

# A second run keeps what is there and reports what .env.example does not name.
echo "RETIRED_SETTING=old-value" >> "$env_file"
setup NO_GPU=1 -- --env-only
check "a second run keeps the password" "$password" "$(get_env_value CUTROOM_PASSWORD "$env_file")"
check_contains "a setting nothing names is reported" RETIRED_SETTING "$output"
check "its value is not printed" "" "$(grep -F old-value <<< "$output" || true)"
setup NO_GPU=1 -- --env-only --new-password
check "--new-password replaces it" yes \
    "$([[ "$(get_env_value CUTROOM_PASSWORD "$env_file")" != "$password" ]] && echo yes)"
check "and leaves the database password, which PostgreSQL already stored" "$db_password" \
    "$(cat "$project/secrets/db_password" 2> /dev/null)"

# Settings from the environment, and a password from a file.
rm -rf "$env_file" "$project/data"
mkdir "$tmp/footage"
setup NO_GPU=1 CUTROOM_DATA_DIR="$tmp/appdata" CUTROOM_MEDIA_DIR="$tmp/footage" CUTROOM_BIND_ADDR=0.0.0.0 \
    CUTROOM_PASSWORD_FILE=/data/secrets/password -- --env-only
check "the data folder from the environment" "$tmp/appdata" "$(get_env_value CUTROOM_DATA_DIR "$env_file")"
check "and it is made" 700 "$(stat -c %a "$tmp/appdata")"
check "an optional setting from the environment" 0.0.0.0 "$(get_env_value CUTROOM_BIND_ADDR "$env_file")"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PORT=6001 -- --env-only
check "the host port from the environment" 6001 "$(get_env_value CUTROOM_PORT "$env_file")"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD_FILE=/data/secrets/password -- --env-only
check "no password is generated beside a password file" "" "$(get_env_value CUTROOM_PASSWORD "$env_file")"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD=given-password-123 -- --env-only
check "a password from the environment is kept" given-password-123 "$(get_env_value CUTROOM_PASSWORD "$env_file")"
check "and not printed" "" "$(grep -F given-password-123 <<< "$output" || true)"
# The server refuses a shorter one, in a container that then restarts for ever.
check "setup asks for the server's shortest password" \
    "$(sed -n 's/^const MIN_PASSWORD: usize = \(.*\);$/\1/p' "$ROOT/crates/cutroom-core/src/config.rs")" \
    "$(sed -n 's/^MIN_PASSWORD=//p' "$ROOT/setup-opencutroom.sh")"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD=eleven-char -- --env-only
check "a password the server refuses fails setup" 1 "$status"
check_contains "and says the length" "12 characters" "$output"
check "and is not printed" "" "$(grep -F eleven-char <<< "$output" || true)"
setup NO_GPU=1 -- --env-only
check "as does one .env already holds" 1 "$status"
setup NO_GPU=1 -- --env-only --new-password
check "--new-password replaces it" 0 "$status"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD=twelve-chars -- --env-only
check "twelve characters are enough" 0 "$status"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD=short CUTROOM_PASSWORD_FILE=/data/secrets/password -- --env-only
check "a password file wins over the value, so its length is not checked" 0 "$status"
setup NO_GPU=1 -- --env-only --new-password
check "--new-password beside a password file is refused" 1 "$status"
check_contains "which names the file setting" "CUTROOM_PASSWORD_FILE" "$output"
check "and changes nothing" short "$(get_env_value CUTROOM_PASSWORD "$env_file")"

# What comes from the shell is written so that it is read back as given (Compose would interpolate a $ and drop
# what follows " #" in a bare value), and is named.
# written VALUE LINE WHAT: a password of VALUE from the shell becomes LINE in .env and reads back as VALUE.
written() {
    rm -f "$env_file"
    setup NO_GPU=1 CUTROOM_PASSWORD="$1" -- --env-only
    check "$3: the line in .env" "$2" "$(grep '^CUTROOM_PASSWORD=' "$env_file")"
    check "$3: read back as given" "$1" "$(get_env_value CUTROOM_PASSWORD "$env_file")"
}
written 'pa$word #1 long-enough' "CUTROOM_PASSWORD='pa\$word #1 long-enough'" "a dollar and a hash"
written "it's-\$5-long-enough" "CUTROOM_PASSWORD='it\\'s-\$5-long-enough'" "a quote inside"
written '"quoted"-long-enough' "CUTROOM_PASSWORD='\"quoted\"-long-enough'" "a quote first"
written 'plain#back\slash-long-enough' 'CUTROOM_PASSWORD=plain#back\slash-long-enough' "a value that is safe bare"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD='ends-in-$-long-enough\' -- --env-only
check "a value no quoting keeps is refused" 1 "$status"
check_contains "and names the key" "CUTROOM_PASSWORD" "$output"
rm -f "$env_file"
# Without anyone to ask, only OpenCutRoom's own settings and the instance's name are stored: a key or a COMPOSE_FILE
# exported for other work stays in the shell.
setup NO_GPU=1 CUTROOM_PORT=6001 COMPOSE_PROJECT_NAME=second ANTHROPIC_API_KEY=not-a-real-key RUST_LOG=trace \
    COMPOSE_FILE=other.yml -- --env-only
check "a run with exported variables succeeds" 0 "$status"
named="$(grep 'from your environment' <<< "$output" || true)"
check_contains "the stored ones are named" "CUTROOM_PORT" "$named"
check_contains "the instance's name among them" "COMPOSE_PROJECT_NAME" "$named"
skipped="$(grep 'Not written' <<< "$output" || true)"
check_contains "and those left out" "ANTHROPIC_API_KEY" "$skipped"
check_contains "also one .env.example does not comment out" "COMPOSE_FILE" "$skipped"
check "the key is not stored" "" "$(get_env_value ANTHROPIC_API_KEY "$env_file")"
check "nor the log level" "" "$(get_env_value RUST_LOG "$env_file")"
check "and COMPOSE_FILE is the default's" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
check "without their values" "" "$(grep -E 'not-a-real-key|6001|other.yml' <<< "$output" || true)"
# With a terminal they are named and asked for; Enter means no.
asked() {
    rm -f "$env_file"
    mkdir -p "$tmp/asked/data" "$tmp/asked/media"
    status=0
    output="$(printf '%b' "$1" | NO_GPU=1 CUTROOM_DATA_DIR="$tmp/asked/data" CUTROOM_MEDIA_DIR="$tmp/asked/media" \
        RUST_LOG=trace script -qec "bash '$project/setup-opencutroom.sh' --env-only" /dev/null 2>&1)" || status=$?
}
asked 'y\n'
check_contains "exported variables are asked about" "RUST_LOG" "$output"
check "yes stores them" trace "$(get_env_value RUST_LOG "$env_file")"
asked '\n\n\n'
check "Enter does not" "" "$(get_env_value RUST_LOG "$env_file")"

# A footage folder the user names must exist: making it would hide an unmounted drive behind an empty folder.
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_MEDIA_DIR="$tmp/unmounted/footage" -- --env-only
check "a named footage folder that is missing fails setup" 1 "$status"
check "and is not made" no "$([[ -e "$tmp/unmounted" ]] && echo yes || echo no)"
check_contains "and is named" "$tmp/unmounted/footage" "$output"
setup NO_GPU=1 -- --env-only
check "as is one that .env already names" 1 "$status"
check "and it is still not made" no "$([[ -e "$tmp/unmounted" ]] && echo yes || echo no)"
rm -rf "$env_file" "${project:?}/media"
setup NO_GPU=1 CUTROOM_MEDIA_DIR=./media -- --env-only
check "the default folder, also written ./media, is made" yes \
    "$([[ "$status" == 0 && -d "$project/media" ]] && echo yes)"

# Typed answers: `read` does not expand ~, and a footage folder that is not there is asked for again, also when .env
# already names it. script(1) gives setup the terminal it asks on.
# typed ANSWERS: setup with ANSWERS typed, HOME in $tmp/home; sets $status and $output.
typed() {
    status=0
    output="$(printf '%b' "$1" | HOME="$tmp/home" NO_GPU=1 script -qec "bash '$project/setup-opencutroom.sh' --env-only" \
        /dev/null 2>&1)" || status=$?
}
folders() {
    printf '%s %s' "$(get_env_value CUTROOM_DATA_DIR "$env_file")" "$(get_env_value CUTROOM_MEDIA_DIR "$env_file")"
}
mkdir -p "$tmp/home/Videos"
tilde="~"
rm -f "$env_file"
typed "$tilde/cutroom\n$tilde/Videos\n"
check "a typed ~ is the home folder" "$tmp/home/cutroom $tmp/home/Videos" "$(folders)"
check "no folder named ~ is made" no "$([[ -e "$project/~" ]] && echo yes || echo no)"
rm -f "$env_file"
typed "$tilde/cutroom\n$tilde/Vidoes\n$tilde/Videos\n"
check "a missing footage folder is asked for again" "$tmp/home/cutroom $tmp/home/Videos" "$(folders)"
check_contains "and named" "$tmp/home/Vidoes" "$output"
set_env_value CUTROOM_MEDIA_DIR "$tmp/home/gone" "$env_file"
typed "$tilde/Videos\n"
check "so is one that .env names" "$tmp/home/cutroom $tmp/home/Videos" "$(folders)"
set_env_value CUTROOM_MEDIA_DIR "$tmp/home/unmounted" "$env_file"
typed '\n'
check "Enter keeps it, and setup stops" "1 $tmp/home/unmounted" "$status $(get_env_value CUTROOM_MEDIA_DIR "$env_file")"
rm -f "$env_file"
setup NO_GPU=1 HOME="$tmp/home" CUTROOM_DATA_DIR='~/cutroom' CUTROOM_MEDIA_DIR='~/Videos' -- --env-only
check "a quoted ~ from the environment is the home folder too" "$tmp/home/cutroom $tmp/home/Videos" "$(folders)"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_DATA_DIR='~someone/data' -- --env-only
check "another user's ~ is refused" 1 "$status"
rm -f "$env_file"

# The modes.
setup NO_GPU=1 -- --env-only --dev
check "--dev chooses the development overlay" \
    docker-compose.yml:docker-compose.override.yml:docker-compose.postgres.yml "$(files)"
setup NO_GPU=1 -- --env-only
check "a run without a mode keeps the chosen one" \
    docker-compose.yml:docker-compose.override.yml:docker-compose.postgres.yml "$(files)"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.override.yml:docker-compose.gpu.yml "$env_file"
setup NO_GPU=1 -- --env-only --prod
check "--prod swaps the mode file and keeps the others" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.gpu.yml "$(files)"
setup NO_GPU=1 -- --env-only --build
check "--build drops the mode file" docker-compose.yml:docker-compose.gpu.yml "$(files)"
setup NO_GPU=1 -- --env-only --dev --prod
check "two modes are refused" 1 "$status"
setup -- --bogus
check "an unknown option is refused" 1 "$status"

# With Docker: the GPU is offered (and taken with --yes) and the suite network the settings name is joined, then the
# image is built. A network that only happens to exist is not joined (tests/shell/test_suite.sh has the services).
set_env_value COMPOSE_FILE docker-compose.yml "$env_file"
setup DOCKER_NETWORKS=open-suite -- --build
check "a network nothing names is not joined" docker-compose.yml:docker-compose.gpu.yml "$(files)"
set_env_value CUTROOM_SUITE_NETWORK open-suite "$env_file"
set_env_value COMPOSE_FILE docker-compose.yml "$env_file"
setup DOCKER_NETWORKS=open-suite -- --build
check "a full run succeeds" 0 "$status"
check "the GPU and suite files are added" \
    docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml "$(files)"
check_contains "the image is built" "compose build" "$(cat "$DOCKER_LOG")"
check "under a local build's own tag" "$version-local" "$(cat "$DOCKER_LOG.version")"
setup DOCKER_NETWORKS=open-suite -- --build
check "a second run adds nothing twice" \
    docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml "$(files)"
set_env_value COMPOSE_FILE docker-compose.yml "$env_file"
setup NO_GPU=1 -- --prod
check "without a GPU or a suite network nothing is added" docker-compose.yml:docker-compose.prod.yml "$(files)"
# A Claude Code installed here is offered for the assistant (the published image holds none): its real file, not the
# native installer's link, goes into CLAUDE_CODE_HOST_BIN.
mkdir -p "$tmp/claude/versions" "$tmp/claude/bin"
printf '#!/bin/sh\n' > "$tmp/claude/versions/2.1.356"
chmod +x "$tmp/claude/versions/2.1.356"
ln -s ../versions/2.1.356 "$tmp/claude/bin/claude"
setup NO_GPU=1 PATH="$tmp/claude/bin:$PATH" -- --prod
check "an installed Claude Code adds its overlay" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.claude.yml "$(files)"
check "with the program's real file" "$tmp/claude/versions/2.1.356" "$(get_env_value CLAUDE_CODE_HOST_BIN "$env_file")"
setup NO_GPU=1 -- --prod
check "a second run keeps it, without a claude on PATH" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.claude.yml "$(files)"
# Claude Code updates itself and drops old versions: a stored file that is gone is replaced by the one on PATH.
mv "$tmp/claude/versions/2.1.356" "$tmp/claude/versions/2.1.357"
ln -sfn ../versions/2.1.357 "$tmp/claude/bin/claude"
setup NO_GPU=1 PATH="$tmp/claude/bin:$PATH" -- --prod
check "a Claude Code that moved is found again" "$tmp/claude/versions/2.1.357" \
    "$(get_env_value CLAUDE_CODE_HOST_BIN "$env_file")"
set_env_value CLAUDE_CODE_HOST_BIN "$tmp/claude/versions/gone" "$env_file"
setup NO_GPU=1 -- --prod
check "one that is gone for good fails setup" 1 "$status"
check_contains "and names the missing file" "$tmp/claude/versions/gone" "$output"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.prod.yml "$env_file"
setup NO_GPU=1 -- --prod
check_contains "without Claude Code, setup says how to get one" "No Claude Code on this computer" "$output"
check_contains "the published image is pulled" "compose pull" "$(cat "$DOCKER_LOG")"
check "and not built" "" "$(grep 'compose build' "$DOCKER_LOG" || true)"
set_env_value CUTROOM_SUITE_NETWORK my-suite "$env_file"
setup NO_GPU=1 DOCKER_NETWORKS=my-suite -- --build
check "the suite network's name comes from .env" docker-compose.yml:docker-compose.suite.yml "$(files)"

# A new .env takes COMPOSE_FILE from the environment, and --build, over the published default.
rm -f "$env_file"
typed_file="$(printf 'y\n' | NO_GPU=1 COMPOSE_FILE=docker-compose.yml:docker-compose.gpu.yml \
    CUTROOM_DATA_DIR="$tmp/asked/data" CUTROOM_MEDIA_DIR="$tmp/asked/media" \
    script -qec "bash '$project/setup-opencutroom.sh' --env-only" /dev/null > /dev/null 2>&1 && files)"
check "COMPOSE_FILE from the environment, when agreed to, is not replaced" \
    docker-compose.yml:docker-compose.gpu.yml "$typed_file"
rm -f "$env_file"
setup NO_GPU=1 -- --env-only --build
check "a new .env with --build builds from the checkout" docker-compose.yml:docker-compose.postgres.yml "$(files)"

# The published image: one that is here is kept, one that cannot be pulled stops setup with the way out.
rm -f "$env_file"
setup NO_GPU=1 DOCKER_IMAGES="davidamacey/opencutroom:$version" DOCKER_PULL_FAIL=1 --
check "an image of this version that is here is enough" 0 "$status"
check "and is not pulled again" "" "$(grep 'compose pull' "$DOCKER_LOG" || true)"
setup NO_GPU=1 DOCKER_PULL_FAIL=1 --
check "a failed pull fails setup" 1 "$status"
check_contains "and names the image" "davidamacey/opencutroom:$version" "$output"
check_contains "and offers the build" "--build" "$output"

# The database (docs/design/15_postgresql_plan.md §6): PostgreSQL for a new .env, never a change to an existing one.
# fresh_project: no .env, no password file and an empty data folder.
fresh_project() {
    rm -rf "$env_file" "${project:?}/secrets" "${project:?}/data" "${project:?}/media"
}
made_password() { cat "$project/secrets/db_password" 2> /dev/null || true; }

fresh_project
setup NO_GPU=1 -- --env-only --database sqlite
check "--database sqlite keeps a new install on SQLite" docker-compose.yml:docker-compose.prod.yml "$(files)"
check "and makes no database password" no "$([[ -e "$project/secrets/db_password" ]] && echo yes || echo no)"
# An install that is on SQLite stays there through an update: setup again changes nothing about it.
echo rows > "$project/data/cutroom.sqlite"
setup NO_GPU=1 -- --env-only
check "an existing SQLite install stays one" "0 docker-compose.yml:docker-compose.prod.yml" "$status $(files)"
check "with no database password" no "$([[ -e "$project/secrets/db_password" ]] && echo yes || echo no)"
setup -- --prod
check "also in a full run" docker-compose.yml:docker-compose.prod.yml:docker-compose.gpu.yml "$(files)"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.prod.yml "$env_file"
# Asked to switch it, setup names the command that moves the data.
setup NO_GPU=1 -- --env-only --database postgres
check "--database postgres over a SQLite store is refused" 1 "$status"
check_contains "and names the move" "./opencutroom.sh database move" "$output"
check "and changes nothing" docker-compose.yml:docker-compose.prod.yml "$(files)"
rm "$project/data/cutroom.sqlite"
echo rows > "$project/data/tool_keys.sqlite"
setup NO_GPU=1 -- --env-only --database postgres
check "as it is over stored tool keys" 1 "$status"
# Nothing to lose: the file the container makes before a first write is empty.
rm "$project/data/tool_keys.sqlite"
: > "$project/data/cutroom.sqlite"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.prod.yml:docker-compose.gate.yml "$env_file"
setup NO_GPU=1 -- --env-only --database postgres
check "--database postgres with no data adds it, the gate staying last" \
    "0 docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.gate.yml" \
    "$status $(files)"
check "with its password" yes "$([[ "$(made_password)" =~ ^[0-9a-f]{48}$ ]] && echo yes)"
kept="$(made_password)"
setup NO_GPU=1 -- --env-only --database postgres
check "asking again changes nothing" \
    "docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.gate.yml $kept" \
    "$(files) $(made_password)"
setup NO_GPU=1 -- --env-only --database sqlite
check "--database sqlite over a PostgreSQL install is refused" 1 "$status"
check_contains "and names the way back" "./opencutroom.sh database undo-move" "$output"
setup NO_GPU=1 -- --env-only --database mysql
check "another database is refused" 1 "$status"
setup -- --database
check "--database needs a value" 1 "$status"

# A new .env over a data folder that holds a SQLite store (a restored or moved install) stays on it.
fresh_project
mkdir -p "$project/data"
echo rows > "$project/data/cutroom.sqlite"
setup NO_GPU=1 -- --env-only
check "a new .env over a SQLite store stays on SQLite" "0 docker-compose.yml:docker-compose.prod.yml" "$status $(files)"
check_contains "and says how to move it" "./opencutroom.sh database move" "$output"
fresh_project
mkdir -p "$project/data"
: > "$project/data/cutroom.sqlite"
setup NO_GPU=1 -- --env-only
check "an empty store holds nothing: PostgreSQL" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"

# A first run that stops later keeps the choice for the next one.
fresh_project
setup NO_GPU=1 CUTROOM_PASSWORD=short -- --env-only
check "the run fails on the password" 1 "$status"
setup NO_GPU=1 -- --env-only --new-password
check "and the next one is still on PostgreSQL" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"

# A volume keeps the password it was made with: a new one would lock the app out.
rm "$project/secrets/db_password"
setup NO_GPU=1 DOCKER_VOLUMES=opencutroom_pgdata --
check "a lost password of an existing database is not replaced" 1 "$status"
check_contains "and the volume is named" opencutroom_pgdata "$output"
check "and no file is made" no "$([[ -e "$project/secrets/db_password" ]] && echo yes || echo no)"
setup NO_GPU=1 DOCKER_VOLUMES=other_pgdata --
check "another instance's volume does not matter" "0 yes" \
    "$status $([[ -s "$project/secrets/db_password" ]] && echo yes)"

# The same for a database in a folder of the user's own.
rm "$project/secrets/db_password"
mkdir -p "$project/own-db/18"
set_env_value CUTROOM_DB_DIR "$project/own-db" "$env_file"
setup NO_GPU=1 --
check "a lost password of a database in a folder is not replaced" 1 "$status"
check_contains "and the folder is named" "$project/own-db" "$output"
rmdir "$project/own-db/18"
setup NO_GPU=1 DOCKER_VOLUMES=opencutroom_pgdata --
check "with an empty folder a password is made, whatever the unused volume holds" "0 yes" \
    "$status $([[ -s "$project/secrets/db_password" ]] && echo yes)"
set_env_value CUTROOM_DB_DIR "" "$env_file"

# The shared server's password is made by the suite's provision: setup never invents one for it.
rm "$project/secrets/db_password"
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.postgres.yml:docker-compose.suite-db.yml "$env_file"
setup NO_GPU=1 -- --env-only
check "without the suite's password setup stops" 1 "$status"
check_contains "and says where it comes from" "suite-db.sh provision opencutroom" "$output"
check "and makes none" no "$([[ -e "$project/secrets/db_password" ]] && echo yes || echo no)"
echo from-the-suite > "$project/secrets/db_password"
setup NO_GPU=1 -- --env-only
check "with it setup goes on" "0 from-the-suite" "$status $(made_password)"
fresh_project

# The one-liner: the script arrives on stdin and fetches the files from OPENCUTROOM_RAW_BASE.
standalone=()
while read -r path; do
    standalone+=("$path")
done < <(awk '/^STANDALONE_FILES=\(/ { f = 1; next } f && /^\)/ { exit } f { print $1 }' "$ROOT/setup-opencutroom.sh")
for path in "${standalone[@]}"; do
    mkdir -p "$(dirname "$project/$path")"
    cp "$ROOT/$path" "$project/$path"
done
check "the installer's version is VERSION" "$version" \
    "$(sed -n 's/^OPENCUTROOM_VERSION="\(.*\)"$/\1/p' "$ROOT/setup-opencutroom.sh")"
rm -f "$env_file"
mkdir -p "$tmp/cwd"

# piped FOLDER [VAR=VALUE...] -- [OPTIONS...]: bash reads the installer from stdin in FOLDER; sets $status and $output.
piped() {
    local folder="$1" vars=()
    shift
    while [[ "$1" != -- ]]; do
        vars+=("$1")
        shift
    done
    shift
    : > "$DOCKER_LOG"
    status=0
    output="$(cd "$folder" && env NO_GPU=1 OPENCUTROOM_RAW_BASE="file://$project" "${vars[@]}" bash -s -- "$@" \
        2>&1 < "$ROOT/setup-opencutroom.sh")" || status=$?
}

for mode in --build --dev; do
    piped "$tmp/cwd" -- --yes --env-only "$mode"
    check "the one-liner refuses $mode: it has no source" 1 "$status"
    check_contains "and says to clone ($mode)" "git clone" "$output"
    check "before anything is downloaded ($mode)" no "$([[ -e "$tmp/cwd/opencutroom" ]] && echo yes || echo no)"
done

# From inside a clone, which it must leave alone.
piped "$project" OPENCUTROOM_DIR="$tmp/install" -- --yes --env-only
check "the one-liner succeeds from a file:// base" 0 "$status"
check "it leaves the folder it was run from alone" no "$([[ -e "$env_file" ]] && echo yes || echo no)"
missing=""
for path in "${standalone[@]}"; do
    cmp -s "$ROOT/$path" "$tmp/install/$path" || missing+="$path "
done
check "every standalone file is there" "" "$missing"
check "the list is not empty" yes "$( ((${#standalone[@]} > 0)) && echo yes || echo no)"
# Every compose file the install pages tell a user to add came with them.
named="$(cd "$ROOT/docs-site/docs/installation" && grep -ohE 'docker-compose(\.[a-z]+)?\.yml' ./*.md | sort -u)"
check "the install pages name compose files" yes "$([[ -n "$named" ]] && echo yes)"
for path in $named; do
    check "a one-line install has $path" yes "$([[ -f "$tmp/install/$path" ]] && echo yes)"
done
# What the fetched compose files mount from the project folder came with them.
for path in $(sed -n 's/.*"seccomp:\([^"]*\)".*/\1/p' "$ROOT/docker-compose.yml"); do
    check "the profile $path is there" yes "$([[ -f "$tmp/install/$path" ]] && echo yes)"
done
for path in docker-compose.{,prod.,gpu.,suite.,audio.,openwebui.,postgres.,suite-db.}yml .env.example VERSION; do
    check "it fetches $path" yes "$([[ -f "$tmp/install/$path" ]] && echo yes)"
done
check "it fetches the management script" yes "$([[ -x "$tmp/install/opencutroom.sh" ]] && echo yes)"
check "and the setup script, to change settings later" yes \
    "$([[ -x "$tmp/install/setup-opencutroom.sh" ]] && echo yes)"
check "it uses the published image and PostgreSQL" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml \
    "$(get_env_value COMPOSE_FILE "$tmp/install/.env")"
check "with its database password beside .env" yes "$([[ -s "$tmp/install/secrets/db_password" ]] && echo yes)"

installed_password="$(get_env_value CUTROOM_PASSWORD "$tmp/install/.env")"
piped "$tmp/cwd" OPENCUTROOM_DIR="$tmp/install" -- --yes
check "a second one-liner run succeeds" 0 "$status"
check "and keeps the password" "$installed_password" "$(get_env_value CUTROOM_PASSWORD "$tmp/install/.env")"
check_contains "and pulls the image" "compose pull" "$(cat "$DOCKER_LOG")"
piped "$tmp/cwd" OPENCUTROOM_DIR="$tmp/install" DOCKER_PULL_FAIL=1 -- --yes
check_contains "a failed pull without source says to clone" "git clone" "$output"
status=0
output="$(bash "$tmp/install/setup-opencutroom.sh" --yes --env-only --build 2>&1 < /dev/null)" || status=$?
check "the installed copy refuses --build too" 1 "$status"
check "and leaves .env as it was" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml \
    "$(get_env_value COMPOSE_FILE "$tmp/install/.env")"

piped "$tmp/cwd" -- --yes --env-only
check "without OPENCUTROOM_DIR it installs into ./opencutroom" yes \
    "$([[ -f "$tmp/cwd/opencutroom/.env" ]] && echo yes)"
# Inside an install, the one-liner updates it: a second one below it would take over its containers with empty data.
echo old > "$tmp/install/VERSION"
piped "$tmp/install" -- --yes --env-only
check "inside an install it updates that one" "0 $version" "$status $(cat "$tmp/install/VERSION")"
check "and makes no second one below it" no "$([[ -e "$tmp/install/opencutroom" ]] && echo yes || echo no)"
check "and keeps its password" "$installed_password" "$(get_env_value CUTROOM_PASSWORD "$tmp/install/.env")"
# A clone's files are git's to change.
cp "$tmp/install/.env" "$env_file"
piped "$project" -- --yes --env-only
check "inside a clone that is set up it is refused" 1 "$status"
check_contains "and says to update the clone" "git" "$output"
check "and nothing is installed there" no "$([[ -e "$project/opencutroom" ]] && echo yes || echo no)"
rm -f "$env_file"
piped "$tmp/cwd" OPENCUTROOM_DIR="$tmp/in\$tall" -- --yes --env-only
check "a folder with a dollar in its name is quoted" "CUTROOM_DATA_DIR='$tmp/in\$tall/data'" \
    "$(grep '^CUTROOM_DATA_DIR=' "$tmp/in\$tall/.env" 2> /dev/null)"
piped "$tmp/cwd" -- --help
check "--help works from the one-liner" 0 "$status"
check_contains "and names the install folder setting" OPENCUTROOM_DIR "$output"

# Without OPENCUTROOM_RAW_BASE the files come from the release tag, never from a branch.
mkdir -p "$tmp/offline"
cat > "$tmp/offline/curl" << 'FAKE'
#!/bin/bash
# A transfer that breaks off: part of the file is written to the -o target.
printf '%s\n' "${@: -1}" >> "$CURL_LOG"
while (($# > 1)); do
    [[ "$1" != -o ]] || echo half > "$2"
    shift
done
exit 22
FAKE
chmod +x "$tmp/offline/curl"
status=0
output="$(cd "$tmp/cwd" && CURL_LOG="$tmp/curl.log" PATH="$tmp/offline:$PATH" OPENCUTROOM_DIR="$tmp/install2" \
    bash -s -- --yes --env-only 2>&1 < "$ROOT/setup-opencutroom.sh")" || status=$?
check "an install that cannot download fails" 1 "$status"
check_contains "and says what could not be fetched" "could not download https://" "$output"
check "the files are fetched from the tag" \
    "https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v$version/${standalone[0]:-}" \
    "$(head -n 1 "$tmp/curl.log" 2> /dev/null)"
check "and nothing half-fetched is left" "" "$(find "$tmp/install2" -type f 2> /dev/null)"

# Every documented one-liner names the same tag.
urls="$(cd "$ROOT" \
    && grep -rhoE 'raw\.githubusercontent\.com/davidamacey/OpenCutRoom/[^/ ]+/' README.md docs-site/docs | sort -u)" || urls="none found"
check "the documented installer URLs name the tag" \
    "raw.githubusercontent.com/davidamacey/OpenCutRoom/v$version/" "$urls"

# The process budget of one install (claude-setup standards/10): every external program setup may run is counted, and
# one that is not named here is not found, so the run fails. A ceiling only goes down.
# mkdir and openssl each grew by one with PostgreSQL: the second password, in its own folder.
declare -A ceiling=(
    [awk]=15 [chmod]=6 [comm]=1 [cp]=1 [df]=1 [grep]=1 [id]=1 [mkdir]=3 [mktemp]=4 [mv]=4 [openssl]=2 [paste]=1
    [sed]=3 [sort]=2 [stat]=1 [touch]=4 [tr]=1 [uname]=1
    # Root also gives the data folder to the app's user; without openssl, od makes the password.
    [chown]=1 [od]=0 [cat]=0 [dirname]=0
)
total_ceiling=50
[[ "$(id -u)" != 0 ]] || total_ceiling=51
mkdir -p "$tmp/count"
for tool in "${!ceiling[@]}"; do
    real="$(command -v "$tool")"
    printf '#!/bin/bash\necho %q >> "$COUNT_LOG"\nexec %q "$@"\n' "$tool" "$real" > "$tmp/count/$tool"
    chmod +x "$tmp/count/$tool"
done
rm -rf "$env_file" "${project:?}/data" "${project:?}/media"
: > "$tmp/count.log"
status=0
COUNT_LOG="$tmp/count.log" PATH="$tmp/count" "$BASH" "$project/setup-opencutroom.sh" --yes --env-only \
    > "$tmp/count.out" 2>&1 < /dev/null || status=$?
check "a counted install succeeds" 0 "$status"
check "no program outside the budget is run" "" "$(grep 'command not found' "$tmp/count.out" || true)"
check "and it is the copy that is set up" yes "$([[ -f "$env_file" ]] && echo yes)"
total=0
for tool in "${!ceiling[@]}"; do
    count="$(grep -cx "$tool" "$tmp/count.log" || true)"
    total=$((total + count))
    ((count <= ceiling[$tool])) \
        || check "processes: $tool stays at or below ${ceiling[$tool]}" "${ceiling[$tool]}" "$count"
done
check "processes: the install starts some" yes "$( ((total > 0)) && echo yes || echo no)"
check "processes: at most $total_ceiling in one install" yes \
    "$( ((total <= total_ceiling)) && echo yes || echo "$total")"

# Every setting .env.example offers is named in a compose file, or writing it in .env would do nothing. The one
# here is read by `./opencutroom.sh engine-models` itself.
unpassed=""
while read -r key; do
    [[ "$key" != CUTROOM_ENGINE_DOWNLOADED_DIR ]] \
        || ! grep -qF "get_env_value $key" "$ROOT/scripts/engine-models.sh" || continue
    grep -qE "^[[:space:]]*(- )?$key(:|\$)|\\$\{${key}[}:?-]" "$ROOT"/docker-compose*.yml || unpassed+="$key "
done < <(sed -n 's/^\(# \)\{0,1\}\(CUTROOM_[A-Z0-9_]*\)=.*/\2/p' "$ROOT/.env.example")
check "every CUTROOM_ setting of .env.example reaches a compose file" "" "$unpassed"

# Only Linux on x86_64 runs the image. WSL2 reports itself as Linux.
mkdir -p "$tmp/uname"
printf '#!/bin/bash\necho "$FAKE_UNAME"\n' > "$tmp/uname/uname"
chmod +x "$tmp/uname/uname"
for machine in "Darwin arm64" "Darwin x86_64" "Linux aarch64" "MINGW64_NT-10.0 x86_64"; do
    rm -f "$env_file"
    setup NO_GPU=1 PATH="$tmp/uname:$PATH" FAKE_UNAME="$machine" -- --env-only
    check "$machine is refused" 1 "$status"
    check_contains "and named ($machine)" "$machine" "$output"
    check "before anything is written ($machine)" no "$([[ -e "$env_file" ]] && echo yes || echo no)"
    piped "$tmp/cwd" PATH="$tmp/uname:$PATH" FAKE_UNAME="$machine" OPENCUTROOM_DIR="$tmp/refused" -- --yes
    check "nothing is downloaded on $machine" no "$([[ -e "$tmp/refused" ]] && echo yes || echo no)"
done
setup NO_GPU=1 PATH="$tmp/uname:$PATH" FAKE_UNAME="Linux x86_64" -- --env-only
check "Linux x86_64 is accepted" 0 "$status"

# The GPU overlay follows the machine: removed when no GPU is left, and a card Docker cannot use gets the toolkit link.
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml "$env_file"
setup NO_GPU=1 -- --build
check "without a GPU its overlay is taken out" docker-compose.yml:docker-compose.suite.yml "$(files)"
check_contains "and it says so" "docker-compose.gpu.yml" "$output"
setup DOCKER_NO_NVIDIA=1 -- --build
check_contains "a working card without the toolkit gets the link" "container-toolkit/latest/install-guide" "$output"
setup NO_GPU=1 -- --build
check "no card, no link" "" "$(grep container-toolkit <<< "$output" || true)"

# Rootless Docker maps user 1000 elsewhere and SELinux refuses an unlabelled folder: both are said, with the way out.
mkdir -p "$tmp/selinux"
printf '#!/bin/bash\necho "${FAKE_SELINUX:-Permissive}"\n' > "$tmp/selinux/getenforce"
chmod +x "$tmp/selinux/getenforce"
setup NO_GPU=1 PATH="$tmp/selinux:$PATH" -- --build
check "a normal daemon gets neither warning" "" "$(grep -iE 'rootless|selinux' <<< "$output" || true)"
setup NO_GPU=1 DOCKER_SECURITY=rootless PATH="$tmp/selinux:$PATH" -- --build
check_contains "rootless Docker is named" "Rootless Docker" "$output"
check_contains "with what to do" "rootless mode is not supported" "$output"
setup NO_GPU=1 FAKE_SELINUX=Enforcing PATH="$tmp/selinux:$PATH" -- --build
check_contains "SELinux enforcing is named" "SELinux" "$output"
check_contains "with the label to give" "chcon -Rt container_file_t" "$output"

# The disk check.
setup NO_GPU=1 MIN_FREE_GB=100000000 -- --env-only
check_contains "little free space is a warning" "GB free where" "$output"
check "but not a failure" 0 "$status"
finish
