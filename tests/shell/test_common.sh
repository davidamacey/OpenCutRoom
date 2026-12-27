#!/bin/bash
# scripts/common.sh: reading and writing .env one line at a time, and the generated password.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=scripts/common.sh
source "$ROOT/scripts/common.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
env_file="$tmp/.env"
export DOCKER_LOG="$tmp/docker.log"

cat > "$env_file" << 'ENV'
# CUTROOM_BIND_ADDR=0.0.0.0
PLAIN=value
SPACED = spaced value # a comment
QUOTED="has # hash"
SINGLE='it\'s'
TWICE=first
TWICE=second
ENV
check "a plain value" value "$(get_env_value PLAIN "$env_file")"
check "spaces and a trailing comment are dropped" "spaced value" "$(get_env_value SPACED "$env_file")"
check "a hash inside quotes stays" "has # hash" "$(get_env_value QUOTED "$env_file")"
check "an escaped single quote" "it's" "$(get_env_value SINGLE "$env_file")"
check "the last line wins" second "$(get_env_value TWICE "$env_file")"
check "a commented line is not a value" "" "$(get_env_value CUTROOM_BIND_ADDR "$env_file")"
check "a missing file is empty" "" "$(get_env_value PLAIN "$tmp/none")"

set_env_value PLAIN 'new\value&' "$env_file"
check "a value is written literally" 'new\value&' "$(get_env_value PLAIN "$env_file")"
set_env_value ADDED yes "$env_file"
check "a new key is appended" yes "$(get_env_value ADDED "$env_file")"
check "each key once" 1 "$(grep -c '^PLAIN=' "$env_file")"
check "the file stays private" 600 "$(stat -c %a "$env_file")"
status=0
(set_env_value BAD $'two\nlines' "$env_file") 2> /dev/null || status=$?
check "a value over two lines is refused" 1 "$status"

one="$(generate_password)"
two="$(generate_password)"
check "a password is 48 hex characters" yes "$([[ "$one" =~ ^[0-9a-f]{48}$ ]] && echo yes)"
check "and new each time" yes "$([[ "$one" != "$two" ]] && echo yes)"

check "the default instance name" opencutroom "$(cd "$tmp" && COMPOSE_PROJECT_NAME="" project_name)"
# The desktop build installs again only when the lock file differs from the one node_modules was made from.
mkdir -p "$tmp/pkg" "$tmp/npm"
printf '#!/bin/bash\n[[ -z "${NPM_FAIL:-}" ]] || exit 1\necho "$PWD $*" >> "$NPM_LOG"\nmkdir -p node_modules\n' \
    > "$tmp/npm/npm"
chmod +x "$tmp/npm/npm"
echo one > "$tmp/pkg/package-lock.json"
export NPM_LOG="$tmp/npm.log"
: > "$NPM_LOG"
installs() {
    PATH="$tmp/npm:$PATH" npm_ci_if_changed "$tmp/pkg"
    wc -l < "$NPM_LOG"
}
check "without node_modules it installs" 1 "$(installs)"
check "an unchanged lock file does not" 1 "$(installs)"
echo two > "$tmp/pkg/package-lock.json"
check "a changed one does" 2 "$(installs)"
mkdir -p "$tmp/old/node_modules"
echo one > "$tmp/old/package-lock.json"
PATH="$tmp/npm:$PATH" npm_ci_if_changed "$tmp/old"
check "so does a node_modules of unknown origin" 3 "$(wc -l < "$NPM_LOG")"
echo three > "$tmp/pkg/package-lock.json"
status=0
(NPM_FAIL=1 PATH="$tmp/npm:$PATH" npm_ci_if_changed "$tmp/pkg") || status=$?
check "a failed install fails" 1 "$status"
check "and is tried again" 4 "$(installs)"
for script in build_desktop.sh build_desktop.ps1; do
    check "$script installs no other way" "" \
        "$(grep -E "Test-Path.*node_modules|-d [^ ]*node_modules" "$ROOT/scripts/$script" || true)"
done

# docker() and nvidia-smi as programs: require_docker asks `command -v`.
fake_docker "$tmp/bin"

# docker info is read once, whole: `docker info | grep -q` under pipefail lost the answer when grep left first and
# docker info died of SIGPIPE.
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
case "$*" in
    info)
        echo " Runtimes: nvidia runc"
        sleep 0.2
        echo " Server Version: 29"
        ;;
    "compose version --short") echo "${DOCKER_COMPOSE_VERSION-5.8.1}" ;;
esac
FAKE
check "a GPU is found while docker info is still writing" yes \
    "$( (DOCKER_INFO="" && has_gpu) 2> /dev/null && echo yes || echo no)"

# require_with [VAR=VALUE...]: require_docker in its own shell; sets $status and $output.
require_with() {
    status=0
    output="$(env "$@" bash -c 'set -euo pipefail; source "$1"; require_docker' _ "$ROOT/scripts/common.sh" 2>&1)" \
        || status=$?
}
# The overlays use !reset and !override, which Compose 2.24.4 added.
for version in 2.24.4 v2.30.0 5.8.1; do
    require_with DOCKER_COMPOSE_VERSION="$version"
    check "Compose $version is new enough" 0 "$status"
done
for version in 2.24.3 v2.20.0-desktop.1 1.29.2; do
    require_with DOCKER_COMPOSE_VERSION="$version"
    check "Compose $version is too old" 1 "$status"
    check_contains "and says the one needed" "2.24.4" "$output"
done
fake_docker "$tmp/bin"
require_with DOCKER_INFO_ERROR="permission denied while trying to connect to the Docker daemon socket"
check "no access to the daemon fails" 1 "$status"
check_contains "and is told apart" "not allowed" "$output"
check_contains "with the way out" "docker group" "$output"
require_with DOCKER_INFO_ERROR="Cannot connect to the Docker daemon. Is the docker daemon running?"
check_contains "a daemon that is not running is to be started" "start it" "$output"
finish
