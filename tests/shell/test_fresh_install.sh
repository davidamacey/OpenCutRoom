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
    "compose config --images") echo "davidamacey/opencutroom:$VERSION" ;;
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
check "no override file stands in for the port" no \
    "$([[ "$files" == *:docker-compose.fresh.yml:* ]] && echo yes || echo no)"

fresh nogpu
check "the nogpu run reaches the first start" yes "$([[ -f "$tmp/up.env" ]] && echo yes || echo "$output")"
check "the nogpu instance has its own host port too" 6673 "$port"
check "the nogpu instance has no GPU overlay on a GPU host" yes \
    "$([[ "$files" != "::" && "$files" != *:docker-compose.gpu.yml:* ]] && echo yes || echo "$files")"
finish
