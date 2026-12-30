# shellcheck shell=bash
# Shared functions of opencutroom.sh and setup-opencutroom.sh. Source it; it only defines things. Adapted from
# OpenAudio's scripts/common.sh, so the sibling apps' scripts behave alike.
#
# .env is never sourced: it is data, read and written one KEY=VALUE line at a time.

# Colours only when the terminal shows them.
if [[ -t 2 ]]; then
    C_RED=$'\033[0;31m' C_GREEN=$'\033[0;32m' C_YELLOW=$'\033[1;33m' C_BLUE=$'\033[0;34m'
    C_BOLD=$'\033[1m' C_OFF=$'\033[0m'
else
    C_RED="" C_GREEN="" C_YELLOW="" C_BLUE="" C_BOLD="" C_OFF=""
fi

# Messages go to stderr, so a function's stdout is only its result.
log_info() { printf '%s[INFO]%s %s\n' "$C_BLUE" "$C_OFF" "$1" >&2; }
log_success() { printf '%s[OK]%s %s\n' "$C_GREEN" "$C_OFF" "$1" >&2; }
log_warn() { printf '%s[WARN]%s %s\n' "$C_YELLOW" "$C_OFF" "$1" >&2; }
log_error() { printf '%s[ERROR]%s %s\n' "$C_RED" "$C_OFF" "$1" >&2; }
log_header() { printf '\n%s=== %s ===%s\n\n' "$C_BOLD" "$1" "$C_OFF" >&2; }

die() {
    log_error "$1"
    exit 1
}

# A person can answer: stdin is a terminal, or (as with `curl ... | bash`) a terminal shows our messages and
# /dev/tty opens. ASSUME_YES=true turns prompting off.
is_interactive() {
    [[ "${ASSUME_YES:-false}" != true ]] || return 1
    [[ -t 0 ]] && return 0
    [[ -t 2 ]] && { : < /dev/tty; } 2> /dev/null
}

# prompt_user PROMPT [DEFAULT]: print the answer, or DEFAULT when nobody can answer or the answer is empty.
# Set PROMPT_SECRET=true to hide what is typed.
prompt_user() {
    local prompt="$1" default="${2:-}" answer=""
    if ! is_interactive; then
        printf '%s\n' "$default"
        return 0
    fi
    local flags=(-r)
    [[ "${PROMPT_SECRET:-false}" != true ]] || flags+=(-s)
    printf '%s' "$prompt" >&2
    if [[ -t 0 ]]; then
        read "${flags[@]}" answer || answer=""
    else
        read "${flags[@]}" answer < /dev/tty || answer=""
    fi
    [[ "${PROMPT_SECRET:-false}" != true ]] || printf '\n' >&2
    printf '%s\n' "${answer:-$default}"
}

# confirm PROMPT: yes with ASSUME_YES=true, no when nobody can answer.
confirm() {
    [[ "${ASSUME_YES:-false}" != true ]] || return 0
    local answer
    answer="$(prompt_user "$1 (y/N): " "n")"
    [[ "$answer" =~ ^[Yy] ]]
}

# generate_password [BYTES]: hex, so it is safe in .env, URLs and shell words.
generate_password() {
    local bytes="${1:-24}"
    if command -v openssl > /dev/null 2>&1; then
        openssl rand -hex "$bytes"
    else
        od -An -tx1 -N "$bytes" /dev/urandom | tr -d ' \n'
        printf '\n'
    fi
}

# get_env_value KEY [FILE]: the value of the last KEY line, read the way Compose reads .env
# (https://docs.docker.com/compose/how-tos/environment-variables/variable-interpolation/#env-file-syntax):
# `=` or `:`, spaces around the value dropped; single quotes literal with \' escaped; double quotes with
# \n \r \t and \\ escapes; a comment after the closing quote, or after a space on an unquoted value, dropped.
# Not done: ${VAR} interpolation and values over several lines.
get_env_value() {
    local key="$1" file="${2:-.env}"
    [[ -f "$file" ]] || return 0
    # The single quote comes in as `sq`: not every awk reads \x27.
    KEY="$key" awk -v sq="'" '
        function quoted(s, q,    out, i, c, n) {
            out = ""
            for (i = 2; i <= length(s); i++) {
                c = substr(s, i, 1)
                if (c == q) return out
                if (c == "\\" && i < length(s)) {
                    n = substr(s, i + 1, 1)
                    if (q == sq) {
                        if (n == q) { out = out q; i++; continue }
                    } else if (n == "n") { out = out "\n"; i++; continue }
                    else if (n == "r") { out = out "\r"; i++; continue }
                    else if (n == "t") { out = out "\t"; i++; continue }
                    else if (n != "$") { out = out n; i++; continue }
                }
                out = out c
            }
            return out
        }
        {
            line = $0
            sub(/^[ \t]+/, "", line)
            k = ENVIRON["KEY"]
            if (substr(line, 1, length(k)) != k) next
            rest = substr(line, length(k) + 1)
            if (rest !~ /^[ \t]*[=:]/) next
            sub(/^[ \t]*[=:]/, "", rest)
            first = rest
            sub(/^[ \t]+/, "", first)
            first = substr(first, 1, 1)
            if (first == "\"" || first == sq) {
                sub(/^[ \t]+/, "", rest)
                value = quoted(rest, first)
            } else {
                if (match(rest, /[ \t]#/)) rest = substr(rest, 1, RSTART - 1)
                gsub(/^[ \t]+|[ \t]+$/, "", rest)
                value = rest
            }
        }
        END { print value }
    ' "$file"
}

# set_env_value KEY VALUE [FILE]: replace the KEY= line or append one. The value is written literally.
set_env_value() {
    local key="$1" value="$2" file="${3:-.env}" tmp
    [[ "$value" != *$'\n'* ]] || die "$key: a value cannot span lines"
    touch "$file"
    tmp="$(mktemp "${file}.XXXXXX")"
    # ENVIRON, not -v: awk -v would interpret backslashes in the value.
    KEY="$key" VALUE="$value" awk -F= '
        $1 == ENVIRON["KEY"] { if (!done) print ENVIRON["KEY"] "=" ENVIRON["VALUE"]; done = 1; next }
        { print }
        END { if (!done) print ENVIRON["KEY"] "=" ENVIRON["VALUE"] }
    ' "$file" > "$tmp"
    chmod 600 "$tmp"
    mv "$tmp" "$file"
}

# unset_env_value KEY: drop every KEY= line of .env. An empty `_FILE` line would stop the start, so a setting is
# removed, not emptied.
unset_env_value() {
    local key="$1" tmp
    [[ -f .env ]] && grep -q "^$key=" .env || return 0
    tmp="$(mktemp .env.XXXXXX)"
    grep -v "^$key=" .env > "$tmp" || true
    chmod 600 "$tmp"
    mv "$tmp" .env
}

# write_setting KEY VALUE: into .env so that Compose and get_env_value both read VALUE back. In a bare value Compose
# would interpolate a $, drop what follows " #" or spaces at an end, and take a quote at the start as a quoted value;
# a single-quoted value is literal, with \' for a quote
# (https://docs.docker.com/compose/how-tos/environment-variables/variable-interpolation/#env-file-syntax).
write_setting() {
    local key="$1" value="$2" quote="'" escaped="\\'"
    if [[ "$value" == *'$'* || "$value" =~ [[:space:]]# || "$value" == [[:space:]\"\']* || "$value" == *[[:space:]] ]]; then
        [[ "$value" != *\\ && "$value" != *"$escaped"* ]] \
            || die "$key: this value cannot be quoted safely; write it into .env by hand"
        value="$quote${value//$quote/$escaped}$quote"
    fi
    set_env_value "$key" "$value"
}

# The overlays' !reset and !override need this Compose
# (https://docs.docker.com/reference/compose-file/merge/#replace-value).
MIN_COMPOSE="2.24.4"

# require_compose: the plugin is there and new enough. A version that is not x.y.z is let through.
require_compose() {
    local version have want
    version="$(docker compose version --short 2> /dev/null)" || die "the 'docker compose' plugin is not installed"
    [[ "$version" =~ ^v?([0-9]+)\.([0-9]+)\.([0-9]+) ]] || return 0
    have=$((10#${BASH_REMATCH[1]} * 1000000 + 10#${BASH_REMATCH[2]} * 1000 + 10#${BASH_REMATCH[3]}))
    [[ "$MIN_COMPOSE" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+) ]]
    want=$((10#${BASH_REMATCH[1]} * 1000000 + 10#${BASH_REMATCH[2]} * 1000 + 10#${BASH_REMATCH[3]}))
    ((have >= want)) || die "Docker Compose $version is too old: $MIN_COMPOSE or newer is needed \
(https://docs.docker.com/compose/install/)"
}

# Sets DOCKER_INFO, so `docker info` is read once.
require_docker() {
    command -v docker > /dev/null 2>&1 || die "docker is not installed: https://docs.docker.com/get-docker/"
    if ! DOCKER_INFO="$(docker info 2>&1)"; then
        [[ "$DOCKER_INFO" != *"permission denied"* ]] || die "your user is not allowed to use Docker: add it to the \
docker group (sudo usermod -aG docker \$USER), then sign out and in again"
        die "the Docker daemon is not reachable; start it and try again"
    fi
    require_compose
}

# An NVIDIA card with a working driver.
has_nvidia_card() {
    command -v nvidia-smi > /dev/null 2>&1 && nvidia-smi > /dev/null 2>&1
}

# A card, and Docker able to hand it to a container. The whole of `docker info` is read before it is searched: piped
# into `grep -q` under pipefail it can die of SIGPIPE, which reads as no GPU.
has_gpu() {
    has_nvidia_card || return 1
    [[ -n "${DOCKER_INFO:-}" ]] || DOCKER_INFO="$(docker info 2> /dev/null)" || return 1
    grep -qi nvidia <<< "$DOCKER_INFO"
}

# project_name: this instance's compose project, which also prefixes its containers and volumes. Compose's
# order: the shell's COMPOSE_PROJECT_NAME, then .env's, then `name:` in docker-compose.yml.
# https://docs.docker.com/compose/how-tos/project-name/
project_name() {
    local name="${COMPOSE_PROJECT_NAME:-$(get_env_value COMPOSE_PROJECT_NAME)}"
    printf '%s\n' "${name:-opencutroom}"
}

# compose_files: COMPOSE_FILE of .env, one file a line.
compose_files() {
    local value
    value="$(get_env_value COMPOSE_FILE)"
    tr ':' '\n' <<< "${value:-docker-compose.yml}" | awk 'NF'
}

has_overlay() {
    grep -qxF "$1" <<< "$(compose_files)"
}

# add_overlay FILE: append FILE to COMPOSE_FILE unless it is there. The gate's file stays last.
add_overlay() {
    has_overlay "$1" && return 0
    local files gate=docker-compose.gate.yml
    if has_overlay "$gate"; then
        files="$(compose_files | grep -vxF "$gate" | paste -sd: -):$1:$gate"
    else
        files="$(compose_files | paste -sd: -):$1"
    fi
    set_env_value COMPOSE_FILE "$files"
}

# remove_overlay FILE: take FILE out of COMPOSE_FILE.
remove_overlay() {
    has_overlay "$1" || return 0
    set_env_value COMPOSE_FILE "$(compose_files | grep -vxF "$1" | paste -sd: -)"
}

# The containers run as this user.
APP_UID=1000

# own_folder DIR: a private folder of the containers' user, made when it is not there; says how to fix one that is not.
own_folder() {
    local dir="$1"
    if [[ ! -d "$dir" ]]; then
        (
            umask 077
            mkdir -p "$dir"
        )
    fi
    chmod 700 "$dir" 2> /dev/null || log_warn "Could not make $dir private (chmod 700)"
    if [[ "$(id -u)" == 0 ]]; then
        chown "$APP_UID:$APP_UID" "$dir"
    fi
    if [[ "$(stat -c %u "$dir")" != "$APP_UID" ]]; then
        log_warn "$dir is not owned by user $APP_UID, which the app runs as. Run:"
        log_warn "  sudo install -d -o $APP_UID -g $APP_UID -m 700 \"$dir\""
        return 1
    fi
}

# COMPOSE_FILE names the overlay of published images; otherwise the image is built from the checkout.
uses_published_images() {
    [[ "${COMPOSE_FILE:-$(get_env_value COMPOSE_FILE)}" == *docker-compose.prod.yml* ]]
}

# npm_ci_if_changed DIR: `npm ci` in DIR unless its node_modules was made from this package-lock.json. The lock's
# hash is kept inside node_modules, so it goes when they do. macOS has shasum, not sha256sum.
npm_ci_if_changed() {
    local dir="$1" hash stamp="$1/node_modules/.lock-sha256"
    if command -v sha256sum > /dev/null 2>&1; then
        hash="$(sha256sum < "$dir/package-lock.json")"
    else
        hash="$(shasum -a 256 < "$dir/package-lock.json")"
    fi
    [[ ! -f "$stamp" || "$(< "$stamp")" != "$hash" ]] || return 0
    (cd "$dir" && npm ci) || die "npm ci failed in $dir"
    echo "$hash" > "$stamp"
}

# The database: PostgreSQL when COMPOSE_FILE names its file, else the SQLite files of the data folder.
DB_PASSWORD_FILE=secrets/db_password

uses_postgres() {
    [[ "${COMPOSE_FILE:-$(get_env_value COMPOSE_FILE)}" == *docker-compose.postgres.yml* ]]
}

uses_suite_database() {
    [[ "${COMPOSE_FILE:-$(get_env_value COMPOSE_FILE)}" == *docker-compose.suite-db.yml* ]]
}

# database_volume: the Docker volume of this instance's own PostgreSQL server.
database_volume() {
    printf '%s_pgdata\n' "$(project_name)"
}

# make_db_password SUITE LOOK: ./secrets/db_password, made once and never replaced, as PostgreSQL stores it when it
# first starts. SUITE true: the password is the suite server's, so none is made. LOOK true (needs Docker): a volume that
# already has another password stops it. The folder keeps this computer's other users out; the file is readable by the
# containers' users, who are not the one who made it.
make_db_password() {
    local suite="$1" look="$2"
    [[ ! -s "$DB_PASSWORD_FILE" ]] || return 0
    if [[ "$suite" == true ]]; then
        die "$DB_PASSWORD_FILE is missing: it is the password the suite's server made. In OpenSuite run \
platform/suite-db.sh provision opencutroom and copy platform/secrets/opencutroom_db_password here (mode 644)"
    fi
    if [[ "$look" == true ]]; then
        local volume folder
        volume="$(database_volume)"
        folder="$(get_env_value CUTROOM_DB_DIR)"
        if [[ -n "$folder" ]]; then
            [[ ! -d "$folder/18" ]] || die "$folder holds a database, but $DB_PASSWORD_FILE is gone. Put the file back \
with its password"
        elif grep -qxF "$volume" <<< "$(docker volume ls -q --filter "name=$volume" 2> /dev/null || true)"; then
            die "the Docker volume $volume holds a database, but $DB_PASSWORD_FILE is gone. Put the file back with its \
password, or delete that database: docker volume rm $volume"
        fi
    fi
    if [[ -d secrets ]]; then
        chmod 700 secrets 2> /dev/null || log_warn "Could not make ./secrets private (chmod 700)"
    else
        (umask 077 && mkdir secrets)
    fi
    # One short write of a new file, so that it has mode 644 from the start; an empty one left behind is not reused.
    [[ ! -e "$DB_PASSWORD_FILE" ]] || rm -f "$DB_PASSWORD_FILE"
    (umask 022 && generate_password > "$DB_PASSWORD_FILE")
    log_success "Made $DB_PASSWORD_FILE, the database password"
}

# export_image_tag: VERSION, the image's tag in docker-compose.yml. A build from the checkout gets "-local", so it
# never stands in for the published image of the same release.
export_image_tag() {
    VERSION="$(cat VERSION)"
    uses_published_images || VERSION+=-local
    export VERSION
}

# repair_claude_path: with docker-compose.claude.yml in use, make CLAUDE_CODE_HOST_BIN name a file that exists. Claude
# Code updates itself and deletes old versions, and Compose refuses to start on a missing file. Call it before anything
# is stopped.
repair_claude_path() {
    local program found
    [[ "${COMPOSE_FILE:-$(get_env_value COMPOSE_FILE)}" == *docker-compose.claude.yml* ]] || return 0
    program="${CLAUDE_CODE_HOST_BIN:-$(get_env_value CLAUDE_CODE_HOST_BIN)}"
    [[ ! -f "$program" ]] || return 0
    found="$(readlink -f "$(command -v claude 2> /dev/null)" 2> /dev/null || true)"
    [[ -f "$found" ]] || die "Claude Code is not at ${program:-(unset)} (CLAUDE_CODE_HOST_BIN in .env) and there is no \
claude on PATH. Install it, or take docker-compose.claude.yml out of COMPOSE_FILE in .env"
    write_setting CLAUDE_CODE_HOST_BIN "$found"
    # The shell's value would win over .env's in Compose.
    unset CLAUDE_CODE_HOST_BIN
    log_info "Claude Code moved: CLAUDE_CODE_HOST_BIN=$found"
}
