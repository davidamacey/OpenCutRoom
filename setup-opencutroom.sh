#!/bin/bash
# OpenCutRoom setup: writes .env (with a new password), makes the data and media folders, checks Docker, the GPU and
# the disk, offers the suite services that are running, then pulls or builds the image. Run it from a clone, or as the one-line installer in
# README.md, which fetches the compose files and scripts and uses the published image. The one-liner works only once
# the release's tag and image are published. The flow follows the sibling apps' setup-openaudio.sh.
# Options and environment variables: ./setup-opencutroom.sh --help
set -euo pipefail

# The release these files belong to; tests/shell/test_setup.sh keeps it equal to VERSION. The one-line installer
# fetches the files of this tag.
OPENCUTROOM_VERSION="0.2.1"
# Empty when bash reads this script from stdin, as the one-line installer does.
SCRIPT_PATH="${BASH_SOURCE[0]:-}"
RAW_BASE="${OPENCUTROOM_RAW_BASE:-https://raw.githubusercontent.com/davidamacey/OpenCutRoom/v$OPENCUTROOM_VERSION}"
# What an install without a clone needs: the compose files it may use, what they read from this folder, the scripts.
STANDALONE_FILES=(
    scripts/common.sh
    scripts/suite.sh
    scripts/engine-models.sh
    docker-compose.yml
    docker-compose.prod.yml
    docker-compose.gpu.yml
    docker-compose.suite.yml
    docker-compose.audio.yml
    docker-compose.openprocessor.yml
    docker-compose.openspeakers.yml
    docker-compose.engine.yml
    docker-compose.engine-gpu.yml
    docker-compose.engine-shared.yml
    docker-compose.openwebui.yml
    docker-compose.claude.yml
    docker-compose.gate.yml
    docker/seccomp.json
    .env.example
    VERSION
    opencutroom.sh
    setup-opencutroom.sh
)

# The server's shortest password (MIN_PASSWORD in crates/cutroom-core/src/config.rs).
MIN_PASSWORD=12
# Below this many free gigabytes where the data folder is, setup warns: renders and generated takes grow there.
MIN_FREE_GB="${MIN_FREE_GB:-20}"
PLACEHOLDER=/path/to/

export ASSUME_YES=false
ENV_ONLY=false
NEW_PASSWORD=false
MODE="" # empty (keep .env's; a new .env uses the published image), build, prod or dev
OPENPROCESSOR_CHOICE=""
OPENSPEAKERS_CHOICE=""
ENGINE_CHOICE=""

usage() {
    cat << 'EOF'
Usage: ./setup-opencutroom.sh [options]
The one-line installer (README.md) takes the same options after `bash -s --`.

Without a mode a new .env uses the published image of VERSION, and an existing .env keeps its mode.
  --build          build the image from this checkout (needs a clone)
  --prod           use the published image of VERSION
  --dev            development: debug logs, the page and skills served from this checkout (needs a clone)

  --yes            answer yes to every question (no prompts)
  --env-only       write .env and the folders, then stop (no Docker needed)
  --new-password   replace CUTROOM_PASSWORD

The suite services are optional. Setup shows what is running and asks before it joins anything; with --yes, or with
nobody to ask, it joins only what an option names:
  --openprocessor auto|CONTAINER|URL|none   the photo and video library
  --openspeakers auto|CONTAINER|URL|none    voices and narration
  --audio-engine shared|own|none            sound features: a shared engine, one of our own (ENGINE_IMAGE), or none
It never starts, stops or changes another project's containers. Keys are asked for without being shown, or taken from
SETUP_OPENPROCESSOR_KEY, SETUP_OPENPROCESSOR_WRITE_KEY, SETUP_OPENSPEAKERS_KEY (only for a proxy in front of it) and
SETUP_ENGINE_SECRET_FILE (a file).

A setting of .env.example that is set in the environment is written to .env after asking. With --yes, or with nobody
to ask, only CUTROOM_* settings and COMPOSE_PROJECT_NAME are. For example:
  CUTROOM_DATA_DIR=/srv/opencutroom CUTROOM_MEDIA_DIR=/srv/footage ./setup-opencutroom.sh --yes

The one-line installer also reads OPENCUTROOM_DIR (the install folder, default ./opencutroom, or the
present folder when that is an install) and OPENCUTROOM_RAW_BASE (where the files are fetched from; default the
release tag of this installer).
MIN_FREE_GB (default 20) is the free space below which setup warns.

.env is created once. Running setup again keeps it and only fills what is still missing. The password is never
printed: it is CUTROOM_PASSWORD in .env.
EOF
}

set_mode() {
    if [[ -n "$MODE" && "$MODE" != "$1" ]]; then
        echo "--build, --prod and --dev exclude each other" >&2
        exit 1
    fi
    MODE="$1"
}

parse_args() {
    local arg
    while (($# > 0)); do
        arg="$1"
        shift
        case "$arg" in
            --openprocessor | --openspeakers | --audio-engine)
                [[ -n "${1:-}" ]] || {
                    echo "$arg needs a value" >&2
                    exit 1
                }
                case "$arg" in
                    --openprocessor) OPENPROCESSOR_CHOICE="$1" ;;
                    --openspeakers) OPENSPEAKERS_CHOICE="$1" ;;
                    *) ENGINE_CHOICE="$1" ;;
                esac
                shift
                ;;
            --yes | -y) ASSUME_YES=true ;;
            --env-only) ENV_ONLY=true ;;
            --new-password) NEW_PASSWORD=true ;;
            --build) set_mode build ;;
            --prod) set_mode prod ;;
            --dev) set_mode dev ;;
            --help | -h)
                usage
                exit 0
                ;;
            *)
                echo "unknown option: $arg" >&2
                exit 1
                ;;
        esac
    done
}

# Only Linux on x86_64 runs the image (WSL2 reports itself as Linux). Checked before anything is downloaded or written.
check_platform() {
    local machine
    machine="$(uname -sm)"
    [[ "$machine" != "Linux x86_64" ]] || return 0
    echo "OpenCutRoom's web app needs Linux on x86_64; this is $machine." \
        "The desktop app runs on other systems: https://github.com/davidamacey/OpenCutRoom/releases" >&2
    exit 1
}

# The sources the image is built from: a clone has them, a one-line install does not.
has_source() {
    [[ -f Dockerfile ]]
}

need_source() {
    echo "--$MODE needs the source: git clone https://github.com/davidamacey/OpenCutRoom" \
        "and run ./setup-opencutroom.sh --$MODE there." >&2
    exit 1
}

# fetch RELATIVE_PATH: download through a .part file, so a broken transfer leaves nothing behind.
fetch() {
    local path="$1"
    [[ "$path" != */* ]] || mkdir -p "${path%/*}"
    if ! curl -fsSL --retry 3 --connect-timeout 10 --max-time 120 -o "$path.part" "$RAW_BASE/$path"; then
        rm -f "$path.part"
        echo "could not download $RAW_BASE/$path" >&2
        exit 1
    fi
    mv "$path.part" "$path"
}

download_files() {
    local target="${OPENCUTROOM_DIR:-./opencutroom}" path
    command -v curl > /dev/null 2>&1 || {
        echo "curl is required" >&2
        exit 1
    }
    # A second install inside this one would have its container names and an empty data folder.
    if [[ -z "${OPENCUTROOM_DIR:-}" && -f .env && -f docker-compose.yml && -f opencutroom.sh ]]; then
        if has_source; then
            echo "This is a clone that is already set up: update it with git and ./opencutroom.sh update," \
                "or name another install folder in OPENCUTROOM_DIR." >&2
            exit 1
        fi
        target=.
    fi
    mkdir -p "$target"
    cd "$target"
    echo "Downloading OpenCutRoom into $PWD" >&2
    for path in "${STANDALONE_FILES[@]}"; do
        fetch "$path"
    done
    chmod +x opencutroom.sh setup-opencutroom.sh
}

# Go to the project folder, fetching the files first when there is no clone, and load the shared functions.
locate_project() {
    local here="" folder=.
    if [[ -n "$SCRIPT_PATH" ]]; then
        [[ "$SCRIPT_PATH" != */* ]] || folder="${SCRIPT_PATH%/*}"
        here="$(cd "${folder:-/}" && pwd)"
    fi
    if [[ -n "$here" && -f "$here/docker-compose.yml" && -f "$here/scripts/common.sh" ]]; then
        cd "$here"
        if [[ "$MODE" == build || "$MODE" == dev ]] && ! has_source; then
            need_source
        fi
    else
        [[ "$MODE" != build && "$MODE" != dev ]] || need_source
        download_files
    fi
    # shellcheck source=scripts/common.sh
    source scripts/common.sh
    # shellcheck source=scripts/suite.sh
    source scripts/suite.sh
}

# Every setting .env.example names, also the commented-out optional ones.
example_keys() {
    sed -n 's/^\(# \)\{0,1\}\([A-Z][A-Z0-9_]*\)=.*/\2/p' .env.example
}

# Settings of .env.example given in the environment win over the file. They are named and asked for, so that a key that
# happens to be exported is not stored unnoticed. With nobody to ask, only OpenCutRoom's own are stored. The
# instance's name is always stored: without it a second instance would take over the first one's containers.
apply_environment() {
    local key exported=() taken=() skipped=()
    while read -r key; do
        [[ -z "${!key:-}" || "$key" == COMPOSE_PROJECT_NAME ]] || exported+=("$key")
    done < <(example_keys)
    if ((${#exported[@]} > 0)); then
        if is_interactive; then
            if confirm "Write these from your environment into .env: ${exported[*]}?"; then
                taken=("${exported[@]}")
            else
                skipped=("${exported[@]}")
            fi
        else
            for key in "${exported[@]}"; do
                if [[ "$key" == CUTROOM_* ]]; then taken+=("$key"); else skipped+=("$key"); fi
            done
        fi
    fi
    [[ -z "${COMPOSE_PROJECT_NAME:-}" ]] || taken+=(COMPOSE_PROJECT_NAME)
    if ((${#taken[@]} > 0)); then
        for key in "${taken[@]}"; do
            write_setting "$key" "${!key}"
        done
        log_info "Written to .env from your environment (values not shown): ${taken[*]}"
    fi
    if ((${#skipped[@]} > 0)); then
        log_warn "Not written to .env from your environment: ${skipped[*]}"
        # Compose would let the shell's value win over .env's for the rest of this run.
        [[ " ${skipped[*]} " != *" COMPOSE_FILE "* ]] || unset COMPOSE_FILE
    fi
}

# The mode file follows the base file and replaces the other mode's; the optional files keep their order.
apply_mode() {
    local mode_file="" files
    case "$MODE" in
        build) ;;
        prod) mode_file=docker-compose.prod.yml ;;
        dev) mode_file=docker-compose.override.yml ;;
        *) return 0 ;;
    esac
    files="$(
        echo docker-compose.yml
        [[ -z "$mode_file" ]] || echo "$mode_file"
        compose_files | grep -vxE 'docker-compose\.(yml|prod\.yml|override\.yml)' || true
    )"
    set_env_value COMPOSE_FILE "$(paste -sd: - <<< "$files")"
    log_success "COMPOSE_FILE=$(get_env_value COMPOSE_FILE)"
}

fill_password() {
    local password
    if [[ "$NEW_PASSWORD" == true && -n "$(get_env_value CUTROOM_PASSWORD_FILE)" ]]; then
        die "the password comes from CUTROOM_PASSWORD_FILE, which wins over CUTROOM_PASSWORD: change that file, or \
take the setting out of .env"
    fi
    if [[ "$NEW_PASSWORD" != true ]]; then
        password="$(get_env_value CUTROOM_PASSWORD)"
        if [[ -n "$(get_env_value CUTROOM_PASSWORD_FILE)" ]]; then
            log_info "The password comes from CUTROOM_PASSWORD_FILE"
            return 0
        fi
        if [[ -n "$password" ]]; then
            # The server refuses a shorter one, in a container that then restarts for ever.
            ((${#password} >= MIN_PASSWORD)) || die "CUTROOM_PASSWORD has fewer than $MIN_PASSWORD characters: \
change it in .env, or run ./setup-opencutroom.sh --new-password"
            return 0
        fi
    fi
    set_env_value CUTROOM_PASSWORD "$(generate_password)"
    log_success "Generated CUTROOM_PASSWORD: sign in with the value in $PWD/.env"
}

# home_path KEY VALUE: set $folder to VALUE with a leading ~ made the home folder. Neither `read` nor .env expands it, and
# a folder named ~ is one careless rm away from the real one.
home_path() {
    folder="$2"
    case "${folder%%/*}" in
        \~) folder="$HOME${folder#\~}" ;;
        \~*) die "$1: write $folder as a full path" ;;
    esac
}

# ask_folder KEY DEFAULT WHAT: while KEY is unset or still the .env.example placeholder, ask for it (DEFAULT when
# nobody answers) and write it as an absolute path. Footage is mounted, never made, so for CUTROOM_MEDIA_DIR a folder
# that is not there is asked for again, also when .env names it; Enter then keeps it, for a drive to be mounted.
ask_folder() {
    local key="$1" default="$2" what="$3" value folder
    value="$(get_env_value "$key")"
    if [[ -n "$value" && "$value" != "$PLACEHOLDER"* ]]; then
        home_path "$key" "$value"
        [[ "$folder" == "$value" ]] || write_setting "$key" "$folder"
        if [[ "$key" != CUTROOM_MEDIA_DIR || -d "$folder" ]] || ! is_interactive; then
            return 0
        fi
        default="$folder"
        log_warn "$folder does not exist"
    fi
    while true; do
        value="$(prompt_user "$what [$default]: " "$default")"
        home_path "$key" "$value"
        [[ "$folder" == /* ]] || folder="$PWD/${folder#./}"
        [[ "$key" == CUTROOM_MEDIA_DIR && "$value" != "$default" && ! -d "$folder" ]] || break
        log_warn "$folder does not exist: footage is only read, so name a folder that is there"
    done
    write_setting "$key" "$folder"
    log_success "$key=$folder"
}

report_unused() {
    local unused
    unused="$(comm -23 \
        <(sed -n 's/^\([A-Za-z_][A-Za-z0-9_]*\)=.*/\1/p' .env | sort -u) \
        <(example_keys | sort -u))"
    unused="${unused//$'\n'/ }"
    [[ -z "${unused// /}" ]] || log_warn "Settings in .env that .env.example does not name: $unused"
}

setup_env() {
    local new=false
    log_header "Settings"
    if [[ ! -f .env ]]; then
        (
            umask 077
            cp .env.example .env
        )
        log_success "Created .env"
        new=true
    else
        log_info "Keeping the existing .env"
    fi
    chmod 600 .env
    apply_environment
    # A new .env uses the published image, unless a mode or COMPOSE_FILE is given.
    [[ "$new" != true || -n "$MODE" || -n "${COMPOSE_FILE:-}" ]] || MODE=prod
    apply_mode
    fill_password
    ask_folder CUTROOM_DATA_DIR ./data "Data folder (projects, renders, films)"
    ask_folder CUTROOM_MEDIA_DIR ./media "Footage folder (read-only)"
    report_unused
}

setup_folders() {
    log_header "Folders"
    local data media
    data="$(get_env_value CUTROOM_DATA_DIR)"
    media="$(get_env_value CUTROOM_MEDIA_DIR)"
    # The store in it holds the suite keys and the assistant's sign-in.
    ! own_folder "$data" || log_success "Data folder: $data"
    # Only the default folder is made. Any other that is missing may be a drive that is not mounted: an empty folder in
    # its place would pass Compose's create_host_path: false.
    if [[ ! -d "$media" ]]; then
        case "$media" in
            "$PWD/media" | ./media | media) mkdir -p "$media" ;;
            *) die "the footage folder $media does not exist: mount or make it, or change CUTROOM_MEDIA_DIR in .env" ;;
        esac
    fi
    log_success "Footage folder: $media (mounted read-only)"
}

check_disk() {
    local data free_kb
    data="$(get_env_value CUTROOM_DATA_DIR)"
    free_kb="$(df -Pk "$data" | awk 'NR == 2 { print $4 }')"
    if [[ -n "$free_kb" ]] && ((free_kb < MIN_FREE_GB * 1024 * 1024)); then
        log_warn "Only $((free_kb / 1024 / 1024)) GB free where $data is; renders and generated takes need room."
    else
        log_success "Disk: $((free_kb / 1024 / 1024)) GB free for the data folder"
    fi
}

# Two Docker setups in which the app cannot use its data folder: say so, and what to do.
check_docker_host() {
    if grep -qx ' *rootless' <<< "$DOCKER_INFO"; then
        log_warn "Rootless Docker: the app's user $APP_UID is another user on this computer, so it cannot write your"
        log_warn "data folder. rootless mode is not supported: use the system's Docker (docker context use default)."
    fi
    if command -v getenforce > /dev/null 2>&1 && [[ "$(getenforce)" == Enforcing ]]; then
        log_warn "SELinux is enforcing: if the app is refused its folders, label them:"
        log_warn "  sudo chcon -Rt container_file_t \"$(get_env_value CUTROOM_DATA_DIR)\" \"$(get_env_value CUTROOM_MEDIA_DIR)\""
    fi
}

check_gpu() {
    if has_gpu; then
        if has_overlay docker-compose.gpu.yml; then
            log_success "NVIDIA GPU: renders use NVENC on every GPU (CUTROOM_GPUS narrows them)"
        elif confirm "An NVIDIA GPU is available to Docker. Use it for renders (docker-compose.gpu.yml)?"; then
            add_overlay docker-compose.gpu.yml
            log_success "Added docker-compose.gpu.yml (CUTROOM_GPUS in .env narrows the GPUs)"
        fi
    else
        log_info "No NVIDIA GPU available to Docker: renders use the CPU."
        if has_nvidia_card; then
            log_info "There is an NVIDIA card: install the NVIDIA Container Toolkit, then run setup again:"
            log_info "https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html"
        fi
        # Compose refuses to start an app that asks for a GPU that is not there.
        if has_overlay docker-compose.gpu.yml; then
            remove_overlay docker-compose.gpu.yml
            log_warn "Removed docker-compose.gpu.yml from COMPOSE_FILE"
        fi
    fi
}

# The published image holds no agent program; a Claude Code installed here can be mounted (docker-compose.claude.yml).
check_claude() {
    if has_overlay docker-compose.claude.yml; then
        repair_claude_path
        log_success "Assistant: your Claude Code ($(get_env_value CLAUDE_CODE_HOST_BIN))"
        return 0
    fi
    local program
    program="$(command -v claude 2> /dev/null || true)"
    if [[ -z "$program" ]]; then
        log_info "No Claude Code on this computer: the assistant needs an agent program. Install Claude Code"
        log_info "(https://code.claude.com/docs/en/setup) and run setup again, or see docker-compose.claude.yml."
        return 0
    fi
    program="$(readlink -f "$program")"
    if confirm "Claude Code is installed here ($program). Let the assistant use it (docker-compose.claude.yml)?"; then
        write_setting CLAUDE_CODE_HOST_BIN "$program"
        add_overlay docker-compose.claude.yml
        log_success "Added docker-compose.claude.yml: sign in to Claude in Settings"
    fi
}

# One network all the suite services share is joined only when CUTROOM_SUITE_NETWORK names it.
check_suite_network() {
    local network
    network="$(get_env_value CUTROOM_SUITE_NETWORK)"
    [[ -n "$network" ]] || return 0
    if ! docker network inspect "$network" > /dev/null 2>&1; then
        log_warn "No Docker network $network (CUTROOM_SUITE_NETWORK): not joined."
    elif has_overlay docker-compose.suite.yml; then
        log_success "Joins the suite network $network"
    elif confirm "Join the suite network $network (docker-compose.suite.yml)?"; then
        add_overlay docker-compose.suite.yml
        log_success "Added docker-compose.suite.yml"
    fi
}

# Pull only when the image is not here: one built or loaded on this computer under the same tag is kept.
pull_missing_image() {
    local image
    # The app's only: an engine of our own uses an image that is already here.
    image="$(docker compose config --images app)"
    if docker image inspect "$image" > /dev/null 2>&1; then
        log_success "The image $image is already here"
    elif ! confirm "Pull the image of release $VERSION now?"; then
        log_info "./opencutroom.sh start pulls it."
    elif ! docker compose pull app; then
        log_error "Could not pull $image. Release $VERSION may not be published yet."
        if has_source; then
            log_info "Build the image from this checkout instead: ./setup-opencutroom.sh --build"
        else
            log_info "Build the image from source instead: git clone https://github.com/davidamacey/OpenCutRoom"
            log_info "then, in that folder: ./setup-opencutroom.sh --build"
        fi
        exit 1
    fi
}

setup_image() {
    local VERSION
    log_header "Image"
    export_image_tag
    if uses_published_images; then
        pull_missing_image
    elif confirm "Build the image now? It fetches and builds the editing engine and takes a while."; then
        docker compose build
    else
        log_info "Later: ./opencutroom.sh start --build"
    fi
}

main() {
    parse_args "$@"
    check_platform
    locate_project
    if [[ "$ENV_ONLY" == true && -n "$OPENPROCESSOR_CHOICE$OPENSPEAKERS_CHOICE$ENGINE_CHOICE" ]]; then
        die "--openprocessor, --openspeakers and --audio-engine look at Docker: leave --env-only out"
    fi
    setup_env
    setup_folders
    check_disk
    if [[ "$ENV_ONLY" == true ]]; then
        return 0
    fi
    log_header "Docker"
    require_docker
    log_success "Docker and the compose plugin"
    check_docker_host
    check_gpu
    check_claude
    check_suite_network
    setup_openprocessor
    setup_openspeakers
    setup_engine
    setup_image
    log_header "Done"
    log_info "Start with ./opencutroom.sh start (in $PWD), then sign in with CUTROOM_PASSWORD from .env."
}

main "$@"
