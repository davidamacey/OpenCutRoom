#!/bin/bash
# Release round: the test tiers of scripts/guards/tiers.toml, the image checks and a fresh install, on one pinned commit.
# It never tags or pushes. Skeleton: the release-round skill of the claude-setup kit, in OpenAudio's shape.
#
# usage: scripts/test/round.sh [--preflight] [--only t1,t2] [--expect-head SHA] [--out DIR]
#   --preflight        check tools, disk and the tree, run no tier
#   --only LIST        run only these tiers (a fix round reruns only the tiers the fixes touched)
#   --expect-head SHA  pin the commit: fail unless HEAD is SHA and the tree is clean
#   --out DIR          results: status.tsv (one row per tier) and verdict.txt (names the commit)
#
# Test tiers of tiers.toml and the round tiers that run them:
#   unit   precommit (cargo test, vitest and the shell tests, among the hooks of both stages) and frontend (vitest
#          again, on a fresh npm ci)
#   postgres  postgres (after precommit, whose build it reuses)
#   e2e    e2e
#   release  this script and fresh_install.sh (the fresh tier)
# docs, images, stack and desktop are build and run steps with no test files of their own.
#
# The stack tier starts its own throwaway instance (port ROUND_STACK_PORT, default 5694) from the image the images tier
# built, on SQLite, so that an install updated from an older release stays proven; e2e and fresh run on PostgreSQL, as
# new installs do. e2e starts another from that image (port E2E_PORT, default 5674); fresh installs beside both. ROUND_DESKTOP=1 adds the desktop tier (on Linux: the deb and the AppImage).
# The images tier tags the image with the commit and with nothing else: :VERSION and :latest, which a live instance's
# .env runs, stay where they are (scripts/build-push.sh or the release's last build moves them). A tier that runs the image (stack, e2e, fresh) is `blocked`, not run,
# unless the image was built from this commit; a red image check alone does not block it. A red tier is never retried
# into green. Exit 0 only when every tier asked for ran and passed.
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.." || exit 2

# Tier name -> command.
declare -A TIER_CMD=(
    [precommit]='export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/.claude/tmp/cargo-target/release}" && .venv/bin/pre-commit run --all-files && .venv/bin/pre-commit run --all-files --hook-stage pre-push'
    [postgres]='CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/.claude/tmp/cargo-target/release}" scripts/test/postgres.sh'
    [frontend]="(cd frontend && npm ci && npm run check && npm test && npm run build) && (cd cutroom-mcp && npm ci && npm run check && npm test && npm run build)"
    [docs]="cd docs-site && npm ci && npm run typecheck && npm run build"
    [images]="build_images"
    [stack]="stack_tier"
    [e2e]='E2E_IMAGE_VERSION="$ROUND_TAG" E2E_PORT="${E2E_PORT:-5674}" scripts/e2e.sh'
    [fresh]='FRESH_IMAGE_TAG="$ROUND_TAG" scripts/test/fresh_install.sh'
    [desktop]="scripts/build_desktop.sh"
)
ORDER=(precommit postgres frontend docs images stack e2e fresh)
OFF=()
if [[ "${ROUND_DESKTOP:-0}" == 1 ]]; then ORDER+=(desktop); else OFF+=(desktop); fi
NEEDS_IMAGES=(stack e2e fresh)
REQUIRED_TOOLS=(git bash docker npm trivy curl cargo)
MIN_FREE_GB=60
TIER_TIMEOUT="${TIER_TIMEOUT:-5400}"

only="" expect="" out="" preflight=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --preflight)
            preflight=1
            shift
            ;;
        --only | --expect-head | --out)
            [[ $# -ge 2 ]] || {
                echo "$1 needs a value" >&2
                exit 2
            }
            case "$1" in
                --only) only="$2" ;;
                --expect-head) expect="$2" ;;
                --out) out="$2" ;;
            esac
            shift 2
            ;;
        *)
            echo "unknown option: $1" >&2
            exit 2
            ;;
    esac
done

head="$(git rev-parse HEAD)" || exit 2
fail=0

# The image docker-compose.yml names, so build-push.sh and the stack agree.
export CUTROOM_REPOSITORY=davidamacey
export IMAGE="$CUTROOM_REPOSITORY/opencutroom"
# The tag of an image built from this tree; a changed tree is not the commit.
ROUND_TAG="$(< VERSION)-g${head:0:12}"
[[ -z "$(git status --porcelain)" ]] || ROUND_TAG+="-dirty"
export ROUND_TAG

# The stack runs beside the live instance, never in its place: its own compose project (so its own container name),
# port, data and footage folders and password; it is stopped again whatever the result. (2026-12-24: run
# from the checkout's .env it tried to recreate the live opencutroom-app.)
stack_tier() {
    local dir="$PWD/.claude/tmp/round-stack" rc=0
    mkdir -p "$dir/data" "$dir/media"
    export COMPOSE_PROJECT_NAME="opencutroom-round" CUTROOM_PORT="${ROUND_STACK_PORT:-5694}" CUTROOM_BIND_ADDR=127.0.0.1
    # opencutroom.sh asks for the VERSION file's image, so an overlay names this round's instead. Background
    # preparation is off, as in docker-compose.test.yml. The password is the round's own: the checkout's .env need not
    # hold one.
    printf 'services:\n  app:\n    image: %s\n    environment:\n      SCARLET_BACKGROUND_PREP: "0"\n' \
        "$IMAGE:$ROUND_TAG" > "$dir/image.yml"
    export CUTROOM_DATA_DIR="$dir/data" CUTROOM_MEDIA_DIR="$dir/media"
    export COMPOSE_FILE="docker-compose.yml:$dir/image.yml"
    CUTROOM_PASSWORD="$(head -c 24 /dev/urandom | base64 | tr -d '/+=')"
    export CUTROOM_PASSWORD
    if grep -qx "$COMPOSE_PROJECT_NAME-app" <<< "$(docker ps -a --format '{{.Names}}')"; then
        echo "stack: $COMPOSE_PROJECT_NAME-app is left from another run; remove it first" >&2
        return 1
    fi
    ./opencutroom.sh start && ./opencutroom.sh health || rc=1
    ./opencutroom.sh stop || rc=1
    return "$rc"
}

# build-push.sh tags the build with --version before it checks it, so an image carrying ROUND_TAG was built from this
# commit whether or not its checks passed. grype is a second opinion to read: it never fails the tier.
build_images() {
    local rc=0
    scripts/build-push.sh --no-push --no-latest --version="$ROUND_TAG" || rc=1
    if docker image inspect "$IMAGE:$ROUND_TAG" > /dev/null 2>&1; then
        if command -v grype > /dev/null; then
            grype "$IMAGE:$ROUND_TAG" || echo "grype: no report"
        else
            echo "grype: not installed, no report"
        fi
    fi
    scripts/release/trivy_gate.sh config . || rc=1
    # The database image new installs pull beside ours.
    scripts/release/trivy_gate.sh --allowlist scripts/release/trivy-allowlist-postgres.txt image \
        "$(sed -n 's/^ *image: \(postgres:.*\)$/\1/p' docker-compose.postgres.yml)" || rc=1
    return "$rc"
}
export -f build_images stack_tier

# Whether there is an image of this commit for the stack, e2e and the fresh install to run.
built_here() { docker image inspect "$IMAGE:$ROUND_TAG" > /dev/null 2>&1; }

check_preflight() {
    local tool free stamp
    for tool in "${REQUIRED_TOOLS[@]}"; do
        command -v "$tool" > /dev/null || {
            echo "preflight: missing tool $tool" >&2
            fail=1
        }
    done
    [[ -x .venv/bin/pre-commit ]] || {
        echo "preflight: no .venv/bin/pre-commit (see CONTRIBUTING.md)" >&2
        fail=1
    }
    # The stamp as engine/prepare.sh writes it: the pinned tag and commit, and every patch's content.
    stamp="$(sed -n 's/^tag=//p' engine/scarlet.pin) $(sed -n 's/^commit=//p' engine/scarlet.pin)"
    stamp+=" $(cat engine/patches/*.patch 2> /dev/null | sha256sum | cut -c1-16)"
    [[ -f engine/.scarlet/.pinned && "$(< engine/.scarlet/.pinned)" == "$stamp" ]] || {
        echo "preflight: engine/.scarlet is missing or older than this tree's pin and patches (run engine/prepare.sh)" >&2
        fail=1
    }
    free="$(df -BG --output=avail . | tail -1 | tr -dc '0-9')"
    [[ "$free" -ge "$MIN_FREE_GB" ]] || {
        echo "preflight: only ${free} GB free (need $MIN_FREE_GB)" >&2
        fail=1
    }
    if [[ -n "$expect" ]]; then
        [[ "$head" == "$expect"* ]] || {
            echo "preflight: HEAD is $head, expected $expect" >&2
            fail=1
        }
        [[ -z "$(git status --porcelain)" ]] || {
            echo "preflight: the tree is not clean" >&2
            fail=1
        }
    fi
    if command -v gh > /dev/null; then
        gh auth status --active > /dev/null 2>&1 || echo "preflight: warning, no active gh account" >&2
    fi
    return "$fail"
}

# A misspelt tier would run nothing and still read as a partial pass: refuse it before any output.
wanted=("${ORDER[@]}")
[[ -n "$only" ]] && IFS=',' read -r -a wanted <<< "$only"
for tier in "${wanted[@]}"; do
    [[ " ${ORDER[*]} " == *" $tier "* ]] || {
        if [[ "$tier" == desktop ]]; then
            echo "the desktop tier is off: set ROUND_DESKTOP=1" >&2
        else
            echo "unknown tier: $tier (one of ${ORDER[*]})" >&2
        fi
        exit 2
    }
done

check_preflight || exit 2
if [[ "$preflight" -eq 1 ]]; then
    echo "preflight ok at $head"
    exit 0
fi

out="${out:-.claude/tmp/round-$(date +%Y%m%d-%H%M%S)}"
mkdir -p "$out"
printf 'tier\tstatus\tseconds\tlog\n' > "$out/status.tsv"

record() { # tier status seconds
    printf '%s\t%s\t%d\t%s\n' "$1" "$2" "$3" "$out/$1.log" >> "$out/status.tsv"
}

ran=() skipped=() red=() blocked=()
for tier in "${ORDER[@]}"; do
    if [[ " ${wanted[*]} " != *" $tier "* ]]; then
        skipped+=("$tier")
        continue
    fi
    if [[ " ${NEEDS_IMAGES[*]} " == *" $tier "* ]] && ! built_here; then
        echo "blocked: $IMAGE was not built from $head (run the images tier)" > "$out/$tier.log"
        record "$tier" blocked 0
        blocked+=("$tier")
        continue
    fi
    start=$SECONDS
    status=pass
    # A tier command is a shell string; its own timeout is bounded, git commands are never wrapped.
    timeout "$TIER_TIMEOUT" bash -c "${TIER_CMD[$tier]}" > "$out/$tier.log" 2>&1 || status=FAIL
    [[ "$status" == pass ]] || red+=("$tier")
    record "$tier" "$status" "$((SECONDS - start))"
    ran+=("$tier")
done

{
    echo "commit: $head"
    echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "tiers run: ${ran[*]:-none}"
    echo "tiers not run: ${skipped[*]:-none}"
    [[ ${#OFF[@]} -eq 0 ]] || echo "tiers off: ${OFF[*]} (ROUND_DESKTOP=1 adds it)"
    if [[ ${#red[@]} -eq 0 && ${#blocked[@]} -eq 0 ]]; then
        if [[ ${#skipped[@]} -eq 0 ]]; then
            echo "verdict: PASS"
        else
            echo "verdict: PASS (partial)"
        fi
    else
        echo "verdict: FAIL (${red[*]:-none red}${blocked[*]:+; blocked: ${blocked[*]}})"
    fi
} > "$out/verdict.txt"
cat "$out/verdict.txt"
[[ ${#red[@]} -eq 0 && ${#blocked[@]} -eq 0 ]]
