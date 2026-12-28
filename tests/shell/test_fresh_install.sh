#!/bin/bash
# What scripts/test/fresh_install.sh starts, up to the first `compose up`: its own host port and, without a GPU, no GPU
# overlay. The one-line installer runs for real from file://; docker and nvidia-smi are fakes (a host with a GPU), so
# nothing is started. It needs port 6673 free, as the script itself does.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=scripts/common.sh
source "$ROOT/scripts/common.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
# `compose up` keeps a copy of the instance's .env and fails, which ends the run there.
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
case "$*" in
    info) echo " Runtimes: nvidia runc" ;;
    "network inspect "*) exit 1 ;;
    "compose config --images app") echo "davidamacey/opencutroom:$VERSION" ;;
    "compose up "*)
        cp .env "$UP_ENV"
        exit 1
        ;;
esac
FAKE
printf '#!/bin/bash\nexit 0\n' > "$tmp/bin/nvidia-smi"
# The script runs only as the container's user, which CI's runner is not.
printf '#!/bin/bash\necho 1000\n' > "$tmp/bin/id"
chmod +x "$tmp/bin/"*

# fresh MODE: a run of one mode; sets $status, $output, $files and $port as `compose up` saw them.
fresh() {
    rm -rf "$tmp/up.env" "$tmp/fresh"
    status=0
    output="$(env PATH="$tmp/bin:$PATH" UP_ENV="$tmp/up.env" FRESH_DIR="$tmp/fresh" FRESH_MODES="$1" \
        CUTROOM_PORT=6002 bash "$ROOT/scripts/test/fresh_install.sh" 2>&1 < /dev/null)" || status=$?
    files=":$(get_env_value COMPOSE_FILE "$tmp/up.env"):"
    port="$(get_env_value CUTROOM_PORT "$tmp/up.env")"
}

fresh gpu
check "the gpu run reaches the first start and stops at the fake" 1 "$status"
check "it did start" yes "$([[ -f "$tmp/up.env" ]] && echo yes || echo "$output")"
check "the instance has its own host port, not the caller's" 6673 "$port"
check "on a GPU host it takes the GPU overlay" yes "$([[ "$files" == *:docker-compose.gpu.yml:* ]] && echo yes)"
check "a new install is on PostgreSQL" yes "$([[ "$files" == *:docker-compose.postgres.yml:* ]] && echo yes)"
check "no override file stands in for the port" no \
    "$([[ "$files" == *:docker-compose.fresh.yml:* ]] && echo yes || echo no)"

fresh nogpu
check "the nogpu run reaches the first start" yes "$([[ -f "$tmp/up.env" ]] && echo yes || echo "$output")"
check "the nogpu instance has its own host port too" 6673 "$port"
check "the nogpu instance has no GPU overlay on a GPU host" yes \
    "$([[ "$files" != "::" && "$files" != *:docker-compose.gpu.yml:* ]] && echo yes || echo "$files")"
# Past the first start, up to sign-in: an update from inside the install folder and a plain docker compose, on the image
# FRESH_IMAGE_TAG names (the round's), with no tag moved. `compose up` now succeeds; curl still fetches the installer's
# files and answers for the app only as far as the web page.
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
echo "${VERSION:-unset} $*" >> "$DOCKER_LOG"
case "$*" in
    info) echo " Runtimes: nvidia runc" ;;
    "network inspect "*) exit 1 ;;
    "compose config --images app") echo "davidamacey/opencutroom:${VERSION:-dev}" ;;
    "compose ps -q app") echo 0123456789ab ;;
    "compose ps"*) [[ "$*" != *--format* ]] || echo "app running healthy" ;;
esac
FAKE
cat > "$tmp/bin/curl" << FAKE
#!/bin/bash
case "\$*" in
    *file://*) exec "$(command -v curl)" "\$@" ;;
    */healthz | *:6673/) printf 200 ;;
    *) printf 000 ;;
esac
FAKE
chmod +x "$tmp/bin/curl"
rm -rf "$tmp/fresh"
status=0
output="$(env PATH="$tmp/bin:$PATH" DOCKER_LOG="$tmp/docker.log" FRESH_DIR="$tmp/fresh" FRESH_MODES=nogpu \
    FRESH_IMAGE_TAG=9.9.9-gabc FRESH_KEEP=1 bash "$ROOT/scripts/test/fresh_install.sh" 2>&1 < /dev/null)" || status=$?
log="$(cat "$tmp/docker.log" 2> /dev/null || true)"
install="$tmp/fresh/nogpu"
check_contains "the run gets as far as sign-in" "/api/status without a session" "$output"
check "with its database password in the install folder" yes "$([[ -s "$install/secrets/db_password" ]] && echo yes)"
check "the install runs the named image" 9.9.9-gabc "$(cat "$install/VERSION" 2> /dev/null)"
check "it looks for no other image" "" "$(grep ' image inspect ' <<< "$log" | grep -v ':9.9.9-gabc$' || true)"
check "it pulls and tags nothing" "" "$(grep -E '^[^ ]+ (compose )?(pull|tag)( |$)' <<< "$log" || true)"
check_contains "it updates from inside the install folder" "update inside the install folder" "$output"
check "which makes no second install" no "$([[ -e "$install/opencutroom" ]] && echo yes || echo no)"
check_contains "it starts with a plain docker compose" "9.9.9-gabc compose up -d --wait --wait-timeout 300" \
    "$(grep -A99 ' compose ps -q app' <<< "$log")"
check_contains "and asks a plain docker compose with no tag for the app" "unset compose ps -q app" "$log"
finish
