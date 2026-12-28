# shellcheck shell=bash
# Small assertions shared by the shell tests, a fake `docker` that records its arguments, and a copy of the project so
# no test touches the checkout. Adapted from OpenAudio's tests/shell/lib.sh.

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export ROOT
FAILURES=0

check() {
    local name="$1" expected="$2" actual="$3"
    if [[ "$expected" == "$actual" ]]; then
        echo "ok   $name"
    else
        echo "FAIL $name: expected [$expected] got [$actual]"
        FAILURES=$((FAILURES + 1))
    fi
}

check_contains() {
    local name="$1" needle="$2" haystack="$3"
    if [[ "$haystack" == *"$needle"* ]]; then
        echo "ok   $name"
    else
        echo "FAIL $name: [$needle] not in [$haystack]"
        FAILURES=$((FAILURES + 1))
    fi
}

# fake_docker DIR: put a `docker` on PATH that appends its arguments to $DOCKER_LOG, and a `nvidia-smi` that fails when
# NO_GPU is set. The fake docker answers:
#   compose ps ...          $DOCKER_PS
#   info                    the NVIDIA runtime, unless NO_GPU or DOCKER_NO_NVIDIA is set, then $DOCKER_SECURITY's lines;
#                           with DOCKER_INFO_ERROR set, that message on stderr and exit 1
#   compose version --short $DOCKER_COMPOSE_VERSION (5.8.1)
#   network inspect NAME    succeeds when NAME is a word of $DOCKER_NETWORKS
#   compose ... run ...     prints $DOCKER_RUN_OUT, reads stdin into $DOCKER_RUN_IN; fails when DOCKER_RUN_FAIL is set
fake_docker() {
    mkdir -p "$1"
    cat > "$1/docker" << 'FAKE'
#!/bin/bash
echo "$*" >> "$DOCKER_LOG"
case "$*" in
    "compose ps"*) printf '%s\n' "${DOCKER_PS:-}" ;;
    info)
        if [[ -n "${DOCKER_INFO_ERROR:-}" ]]; then
            echo "$DOCKER_INFO_ERROR" >&2
            exit 1
        fi
        [[ -n "${NO_GPU:-}${DOCKER_NO_NVIDIA:-}" ]] || echo " Runtimes: nvidia runc"
        [[ -z "${DOCKER_SECURITY:-}" ]] || printf ' Security Options:\n  %s\n' "$DOCKER_SECURITY"
        ;;
    "compose version --short") echo "${DOCKER_COMPOSE_VERSION-5.8.1}" ;;
    "network inspect "*) [[ " ${DOCKER_NETWORKS:-} " == *" $3 "* ]] ;;
    "compose "*" run "* | "compose run "*)
        [[ -z "${DOCKER_RUN_FAIL:-}" ]] || exit 1
        if [[ -n "${DOCKER_RUN_IN:-}" ]]; then cat > "$DOCKER_RUN_IN"; fi
        printf '%s' "${DOCKER_RUN_OUT:-}"
        ;;
esac
FAKE
    cat > "$1/nvidia-smi" << 'FAKE'
#!/bin/bash
[[ -z "${NO_GPU:-}" ]]
FAKE
    chmod +x "$1/docker" "$1/nvidia-smi"
    PATH="$1:$PATH"
    export PATH
}

# project_copy DIR: what a clone has, as far as the scripts look.
project_copy() {
    mkdir -p "$1/scripts"
    cp "$ROOT/opencutroom.sh" "$ROOT/setup-opencutroom.sh" "$ROOT/.env.example" "$ROOT/docker-compose.yml" \
        "$ROOT/VERSION" "$1/"
    cp "$ROOT/scripts/common.sh" "$ROOT/scripts/suite.sh" "$ROOT/scripts/engine-models.sh" "$ROOT/scripts/database.sh" \
        "$1/scripts/"
}

finish() {
    if ((FAILURES > 0)); then
        echo "$FAILURES check(s) failed"
        exit 1
    fi
}
