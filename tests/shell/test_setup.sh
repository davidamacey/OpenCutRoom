#!/bin/bash
# setup-opencutroom.sh on a copy of the project: a fake docker, no network, no prompts.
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
fake_docker "$tmp/bin"
# Images: `compose config --images` names the app's, `image inspect` finds those in $DOCKER_IMAGES, and `compose pull`
# fails when DOCKER_PULL_FAIL is set. Everything else is the shared fake's.
mv "$tmp/bin/docker" "$tmp/bin/docker.shared"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
case "$*" in
    "compose config --images") echo "davidamacey/opencutroom:${VERSION:-dev}" ;;
    "image inspect "*) [[ " ${DOCKER_IMAGES:-} " == *" $3 "* ]] ;;
    "compose pull") echo "$*" >> "$DOCKER_LOG" && [[ -z "${DOCKER_PULL_FAIL:-}" ]] ;;
    *) exec "${0%/*}/docker.shared" "$@" ;;
esac
FAKE
chmod +x "$tmp/bin/docker"
project="$tmp/project"
project_copy "$project"
env_file="$project/.env"
version="$(cat "$ROOT/VERSION")"

# Nothing of the developer's own settings reaches the runs.
unset COMPOSE_FILE COMPOSE_PROJECT_NAME CUTROOM_PASSWORD CUTROOM_PASSWORD_FILE CUTROOM_DATA_DIR CUTROOM_MEDIA_DIR \
    CUTROOM_SUITE_NETWORK CUTROOM_GPU NO_GPU DOCKER_NETWORKS MIN_FREE_GB DOCKER_IMAGES DOCKER_PULL_FAIL VERSION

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
check "a new .env uses the published image" docker-compose.yml:docker-compose.prod.yml "$(files)"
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

# Settings from the environment, and a password from a file.
rm -rf "$env_file" "$project/data"
setup NO_GPU=1 CUTROOM_DATA_DIR="$tmp/appdata" CUTROOM_MEDIA_DIR="$tmp/footage" CUTROOM_BIND_ADDR=0.0.0.0 \
    CUTROOM_PASSWORD_FILE=/data/secrets/password -- --env-only
check "the data folder from the environment" "$tmp/appdata" "$(get_env_value CUTROOM_DATA_DIR "$env_file")"
check "and it is made" 700 "$(stat -c %a "$tmp/appdata")"
check "an optional setting from the environment" 0.0.0.0 "$(get_env_value CUTROOM_BIND_ADDR "$env_file")"
check "no password is generated beside a password file" "" "$(get_env_value CUTROOM_PASSWORD "$env_file")"
rm -f "$env_file"
setup NO_GPU=1 CUTROOM_PASSWORD=given-password-123 -- --env-only
check "a password from the environment is kept" given-password-123 "$(get_env_value CUTROOM_PASSWORD "$env_file")"
check "and not printed" "" "$(grep -F given-password-123 <<< "$output" || true)"

# The modes.
setup NO_GPU=1 -- --env-only --dev
check "--dev chooses the development overlay" docker-compose.yml:docker-compose.override.yml "$(files)"
setup NO_GPU=1 -- --env-only
check "a run without a mode keeps the chosen one" docker-compose.yml:docker-compose.override.yml "$(files)"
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

# With Docker: the GPU and the suite network are offered (and taken with --yes), then the image is built.
set_env_value COMPOSE_FILE docker-compose.yml "$env_file"
setup DOCKER_NETWORKS=open-suite -- --build
check "a full run succeeds" 0 "$status"
check "the GPU and suite files are added" \
    docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml "$(files)"
check_contains "the image is built" "compose build" "$(cat "$DOCKER_LOG")"
setup DOCKER_NETWORKS=open-suite -- --build
check "a second run adds nothing twice" \
    docker-compose.yml:docker-compose.gpu.yml:docker-compose.suite.yml "$(files)"
set_env_value COMPOSE_FILE docker-compose.yml "$env_file"
setup NO_GPU=1 -- --prod
check "without a GPU or a suite network nothing is added" docker-compose.yml:docker-compose.prod.yml "$(files)"
check_contains "the published image is pulled" "compose pull" "$(cat "$DOCKER_LOG")"
check "and not built" "" "$(grep 'compose build' "$DOCKER_LOG" || true)"
set_env_value CUTROOM_SUITE_NETWORK my-suite "$env_file"
setup NO_GPU=1 DOCKER_NETWORKS=my-suite -- --build
check "the suite network's name comes from .env" docker-compose.yml:docker-compose.suite.yml "$(files)"

# A new .env takes COMPOSE_FILE from the environment, and --build, over the published default.
rm -f "$env_file"
setup NO_GPU=1 COMPOSE_FILE=docker-compose.yml:docker-compose.gpu.yml -- --env-only
check "COMPOSE_FILE from the environment is not replaced" docker-compose.yml:docker-compose.gpu.yml "$(files)"
rm -f "$env_file"
setup NO_GPU=1 -- --env-only --build
check "a new .env with --build builds from the checkout" docker-compose.yml "$(files)"

# The published image: one that is here is kept, one that cannot be pulled stops setup with the way out.
rm -f "$env_file"
setup NO_GPU=1 DOCKER_IMAGES="davidamacey/opencutroom:$version" DOCKER_PULL_FAIL=1 --
check "an image of this version that is here is enough" 0 "$status"
check "and is not pulled again" "" "$(grep 'compose pull' "$DOCKER_LOG" || true)"
setup NO_GPU=1 DOCKER_PULL_FAIL=1 --
check "a failed pull fails setup" 1 "$status"
check_contains "and names the image" "davidamacey/opencutroom:$version" "$output"
check_contains "and offers the build" "--build" "$output"

# The disk check.
setup NO_GPU=1 MIN_FREE_GB=100000000 -- --env-only
check_contains "little free space is a warning" "GB free where" "$output"
check "but not a failure" 0 "$status"
finish
