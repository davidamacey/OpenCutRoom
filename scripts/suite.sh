# shellcheck shell=bash
# The suite services for setup-opencutroom.sh: what is running here, what to join, and the settings that reach it.
# Source it after scripts/common.sh. It only reads other projects' containers (`docker ps`, `docker network inspect`):
# it never starts, stops or changes one, and it joins nothing that was not chosen.

# The address and name of an engine, ours or a shared one, on the network the app reaches it by.
ENGINE_URL=http://ot-engine:8710
ENGINE_CLIENT=opencutroom

# find_running openprocessor|openspeakers|engine: one PROJECT|CONTAINER|NETWORKS line per running container that could
# be it. Test stacks (otfresh-*) and this instance's own containers are never offered.
find_running() {
    local kind="$1" own project service image name networks base
    own="$(project_name)"
    while IFS='|' read -r project service image name networks; do
        [[ -n "$name" && "$project" != "$own" && "$project $image $name" != *otfresh* ]] || continue
        base="${image##*/}"
        base="${base%%[:@]*}"
        case "$kind" in
            openprocessor)
                [[ "$service" == api && ("$base" == openprocessor || "$base" == openprocessor-server) ]] || continue
                ;;
            openspeakers)
                [[ "$service" == backend && ("$base" == open_speakers-backend || "$base" == openspeakers-backend) ]] \
                    || continue
                ;;
            engine) [[ "$service" == ot-engine || "$base" == opentranscribe-engine ]] || continue ;;
        esac
        printf '%s|%s|%s\n' "$project" "$name" "$networks"
    done < <(docker ps --format \
        '{{.Label "com.docker.compose.project"}}|{{.Label "com.docker.compose.service"}}|{{.Image}}|{{.Names}}|{{.Networks}}' \
        2> /dev/null)
}

show_found() {
    local label="$1" line project name
    shift
    for line in "$@"; do
        IFS='|' read -r project name _ <<< "$line"
        log_info "Running here: $label in the container $name (project $project)"
    done
}

# pick LABEL CHOICE LINE...: the line CHOICE names, by container or project; `auto` takes the only one.
pick() {
    local label="$1" choice="$2" line project name names=()
    shift 2
    for line in "$@"; do
        IFS='|' read -r project name _ <<< "$line"
        names+=("$name")
        if [[ "$choice" == "$name" || "$choice" == "$project" || ("$choice" == auto && $# -eq 1) ]]; then
            printf '%s\n' "$line"
            return 0
        fi
    done
    if [[ "$choice" == auto && $# -gt 1 ]]; then
        die "more than one is running: name one of ${names[*]}"
    fi
    die "no running $label matches $choice (running: ${names[*]:-none}); give its address instead"
}

# The network of PROJECT's own among NETWORKS (comma-separated), else the first.
own_network() {
    local project="$1" network first=""
    local -a networks
    IFS=, read -r -a networks <<< "$2"
    for network in "${networks[@]}"; do
        first="${first:-$network}"
        if [[ "$network" == "$project"_* ]]; then
            first="$network"
            break
        fi
    done
    printf '%s\n' "$first"
}

# write_secret NAME VALUE: a private file in the data folder, which the app sees as /data/secrets/NAME.
write_secret() {
    local dir
    dir="$(get_env_value CUTROOM_DATA_DIR)/secrets"
    own_folder "$dir" || true
    (
        umask 077
        printf '%s\n' "$2" > "$dir/$1"
    )
    chmod 600 "$dir/$1"
    [[ "$(id -u)" != 0 ]] || chown "$APP_UID:$APP_UID" "$dir/$1"
}

secret_path() {
    printf '%s/secrets/%s\n' "$(get_env_value CUTROOM_DATA_DIR)" "$1"
}

# store_key SETTING FILE GIVEN PROMPT: ask for a key without showing it, keep it in a secret file and name that file.
store_key() {
    local setting="$1" file="$2" value="$3" prompt="$4"
    if [[ -z "$value" && -n "$(get_env_value "${setting}_FILE")$(get_env_value "$setting")" ]]; then
        log_success "$setting: already set"
        return 0
    fi
    [[ -n "$value" ]] || value="$(PROMPT_SECRET=true prompt_user "$prompt: ")"
    if [[ -z "$value" ]]; then
        log_info "No key stored for $setting: add it in Settings, or run setup again."
        return 0
    fi
    write_secret "$file" "$value"
    unset_env_value "$setting"
    set_env_value "${setting}_FILE" "/data/secrets/$file"
    log_success "$setting: stored in $(secret_path "$file"), mode 0600"
}

library_keys() {
    log_info "The library needs a person's API key with the scopes library.read and curation.read (make it in"
    log_info "OpenProcessor's settings)."
    store_key CUTROOM_OPENPROCESSOR_KEY openprocessor_key "${SETUP_OPENPROCESSOR_KEY:-}" \
        "Read key (Enter to add it later)"
    log_info "Writing to the library is optional and uses a second key with curation.read, library.write and curation.write."
    store_key CUTROOM_OPENPROCESSOR_WRITE_KEY openprocessor_write_key "${SETUP_OPENPROCESSOR_WRITE_KEY:-}" \
        "Write key (Enter to leave it out)"
}

forget_library_keys() {
    local setting
    for setting in CUTROOM_OPENPROCESSOR_KEY CUTROOM_OPENPROCESSOR_WRITE_KEY; do
        unset_env_value "$setting"
        unset_env_value "${setting}_FILE"
    done
}

# ask_service LABEL LINE...: what a person chooses; nothing on Enter.
ask_service() {
    local label="$1" project name
    shift
    if (($# == 1)); then
        IFS='|' read -r project name _ <<< "$1"
        ! confirm "Use the $label in $name?" || printf '%s\n' "$name"
    elif (($# > 1)); then
        prompt_user "Which one (a container name above, an address, or Enter for none): " ""
    else
        prompt_user "Address of $label (Enter to leave it out): " ""
    fi
}

# join_service LABEL OVERLAY NETWORK_SETTING PORT CHOICE LINE...: set $url to the address CHOICE stands for. A container
# is reached on its own network, which its overlay joins; an address needs none.
join_service() {
    local label="$1" overlay="$2" setting="$3" port="$4" choice="$5" line project name networks
    shift 5
    case "$choice" in
        http://* | https://*)
            url="$choice"
            remove_overlay "$overlay"
            unset_env_value "$setting"
            ;;
        *)
            line="$(pick "$label" "$choice" "$@")" || exit 1
            IFS='|' read -r project name networks <<< "$line"
            url="http://$name:$port"
            write_setting "$setting" "$(own_network "$project" "$networks")"
            add_overlay "$overlay"
            ;;
    esac
}

# setup_openprocessor: --openprocessor auto|CONTAINER|URL|none, else what a person answers.
setup_openprocessor() {
    local choice="${OPENPROCESSOR_CHOICE:-}" url old project name
    local -a found
    log_header "Photo and video library (OpenProcessor)"
    mapfile -t found < <(find_running openprocessor)
    show_found OpenProcessor "${found[@]}"
    old="$(get_env_value CUTROOM_OPENPROCESSOR_URL)"
    if [[ -z "$choice" ]]; then
        if [[ -n "$old" ]]; then
            log_success "Set to $old"
            library_keys
            return 0
        fi
        if ! is_interactive; then
            if ((${#found[@]} > 0)); then
                IFS='|' read -r project name _ <<< "${found[0]}"
                log_info "Not joined. To join it: ./setup-opencutroom.sh --openprocessor $name"
            else
                log_info "Left out: add it later in Settings, or run setup again."
            fi
            return 0
        fi
        choice="$(ask_service OpenProcessor "${found[@]}")"
        [[ -n "$choice" ]] || return 0
    fi
    if [[ "$choice" == none ]]; then
        remove_overlay docker-compose.openprocessor.yml
        unset_env_value CUTROOM_OPENPROCESSOR_URL
        unset_env_value CUTROOM_OPENPROCESSOR_NETWORK
        forget_library_keys
        log_info "The library is left out."
        return 0
    fi
    join_service OpenProcessor docker-compose.openprocessor.yml CUTROOM_OPENPROCESSOR_NETWORK 8000 "$choice" \
        "${found[@]}"
    # A key belongs to the library it was made in: it does not follow to another address.
    [[ -z "$old" || "$old" == "$url" ]] || forget_library_keys
    write_setting CUTROOM_OPENPROCESSOR_URL "$url"
    log_success "OpenProcessor: $url"
    library_keys
}

# OpenSpeakers has no key of its own; one for a proxy in front of it comes from SETUP_OPENSPEAKERS_KEY or Settings.
speakers_key() {
    [[ -z "${SETUP_OPENSPEAKERS_KEY:-}" ]] \
        || store_key CUTROOM_OPENSPEAKERS_KEY openspeakers_key "$SETUP_OPENSPEAKERS_KEY" ""
}

forget_speakers_key() {
    unset_env_value CUTROOM_OPENSPEAKERS_KEY
    unset_env_value CUTROOM_OPENSPEAKERS_KEY_FILE
}

# setup_openspeakers: --openspeakers auto|CONTAINER|URL|none, else what a person answers.
setup_openspeakers() {
    local choice="${OPENSPEAKERS_CHOICE:-}" url old name
    local -a found
    log_header "Voices and narration (OpenSpeakers)"
    mapfile -t found < <(find_running openspeakers)
    show_found OpenSpeakers "${found[@]}"
    old="$(get_env_value CUTROOM_OPENSPEAKERS_URL)"
    if [[ -z "$choice" ]]; then
        if [[ -n "$old" ]]; then
            log_success "Set to $old"
            speakers_key
            return 0
        fi
        if ! is_interactive; then
            if ((${#found[@]} > 0)); then
                IFS='|' read -r _ name _ <<< "${found[0]}"
                log_info "Not joined. To join it: ./setup-opencutroom.sh --openspeakers $name"
            else
                log_info "Left out: add it later in Settings, or run setup again."
            fi
            return 0
        fi
        choice="$(ask_service OpenSpeakers "${found[@]}")"
        [[ -n "$choice" ]] || return 0
    fi
    if [[ "$choice" == none ]]; then
        remove_overlay docker-compose.openspeakers.yml
        unset_env_value CUTROOM_OPENSPEAKERS_URL
        unset_env_value CUTROOM_OPENSPEAKERS_NETWORK
        forget_speakers_key
        log_info "Narration is left out."
        return 0
    fi
    join_service OpenSpeakers docker-compose.openspeakers.yml CUTROOM_OPENSPEAKERS_NETWORK 8080 "$choice" "${found[@]}"
    [[ -z "$old" || "$old" == "$url" ]] || forget_speakers_key
    write_setting CUTROOM_OPENSPEAKERS_URL "$url"
    log_success "OpenSpeakers: $url"
    log_info "Its voices have licences of their own, some non-commercial: the Narrate dialog shows them."
    speakers_key
}

# The folder sound goes through, on this computer.
share_folder() {
    local share
    share="$(get_env_value CUTROOM_AUDIO_SHARE_HOST_DIR)"
    share="${share:-$PWD/audio-share}"
    own_folder "$share" || true
    write_setting CUTROOM_AUDIO_SHARE_HOST_DIR "$share"
    printf '%s\n' "$share"
}

# Take out our settings for an engine, so a switch leaves none behind.
forget_engine() {
    local key
    [[ "$(get_env_value CUTROOM_TRANSCRIBE_URL)" == "$ENGINE_URL" ]] || return 0
    for key in URL KEY KEY_FILE CLIENT CLIENT_SECRET_FILE; do
        unset_env_value "CUTROOM_TRANSCRIBE_$key"
    done
}

remove_engine_overlays() {
    local name
    for name in engine-gpu engine engine-shared audio; do
        remove_overlay "docker-compose.$name.yml"
    done
}

# The client's secret: the file its operator gave, else a new one for them to take. Prints "made" when it is new.
client_secret() {
    local given="${SETUP_ENGINE_SECRET_FILE:-}" secret
    [[ ! -s "$(secret_path engine_client)" ]] || return 0
    [[ -n "$given" ]] \
        || given="$(prompt_user "Path of the client secret the engine's operator gave you (Enter to make one): " "")"
    if [[ -n "$given" ]]; then
        [[ "${given##*/}" != *internal* ]] \
            || die "$given looks like the engine's own internal secret: ask its operator for a client of your own"
        [[ -r "$given" ]] || die "cannot read $given"
        secret="$(< "$given")"
    else
        secret="$(generate_password 32)"
        echo made
    fi
    [[ ${#secret} -ge 32 && "$secret" != *$'\n'* ]] || die "a client secret is one line of 32 or more characters"
    write_secret engine_client "$secret"
}

# The stanza the engine's operator adds for us; the secret itself is never printed.
client_stanza() {
    cat >&2 << END

Ask the engine's operator to add this client to its configuration, and to give it the secret in
$(secret_path engine_client) as that file:

[[auth.clients]]
name = "$ENGINE_CLIENT"
secret_file = "/run/secrets/ot_engine_client_$ENGINE_CLIENT"
admin = false
scratch_dir = "$ENGINE_CLIENT"
max_class = "bulk"
max_in_flight = 4

and to mount $1, read-only, at <scratch.root>/clients/$ENGINE_CLIENT in the engine.

END
}

shared_engine() {
    local network made scratch share
    network="$(get_env_value CUTROOM_ENGINE_NETWORK)"
    network="${network:-ot-engine-shared}"
    docker network inspect "$network" > /dev/null 2>&1 \
        || die "there is no Docker network $network: the shared engine is not running here (CUTROOM_ENGINE_NETWORK)"
    made="$(client_secret)" || exit 1
    scratch="$(get_env_value CUTROOM_AUDIO_ENGINE_SHARE_DIR)"
    [[ -n "$scratch" && "$scratch" != /scratch/opencutroom ]] || scratch="/scratch/clients/$ENGINE_CLIENT"
    share="$(share_folder)" || exit 1
    remove_engine_overlays
    forget_engine
    add_overlay docker-compose.audio.yml
    add_overlay docker-compose.engine-shared.yml
    write_setting CUTROOM_TRANSCRIBE_URL "$ENGINE_URL"
    unset_env_value CUTROOM_TRANSCRIBE_KEY
    unset_env_value CUTROOM_TRANSCRIBE_KEY_FILE
    set_env_value CUTROOM_TRANSCRIBE_CLIENT "$ENGINE_CLIENT"
    set_env_value CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE /data/secrets/engine_client
    write_setting CUTROOM_AUDIO_ENGINE_SHARE_DIR "$scratch"
    [[ "$made" != made ]] || client_stanza "$share"
    log_success "Audio engine: the shared one, as the client $ENGINE_CLIENT"
}

# The card for our own engine, or nothing for the CPU.
engine_card() {
    local card="${SETUP_ENGINE_GPU:-$(get_env_value CUTROOM_ENGINE_GPU)}"
    if ! has_gpu; then
        [[ -z "$card" ]] || log_warn "Docker has no NVIDIA GPU here: the engine runs on the CPU."
        return 0
    fi
    [[ -n "$card" ]] \
        || card="$(prompt_user "Number of the graphics card the engine may use (Enter for the CPU): " "")"
    [[ -z "$card" || "$card" =~ ^[0-9]+$ ]] || die "a graphics card is a number (nvidia-smi lists them): $card"
    printf '%s\n' "$card"
}

# The image of an engine of our own, when it is on this computer.
engine_image() {
    local image="${ENGINE_IMAGE:-$(get_env_value ENGINE_IMAGE)}"
    [[ -n "$image" ]] && docker image inspect "$image" > /dev/null 2>&1 && printf '%s\n' "$image"
}

own_engine() {
    local image models data card downloaded
    image="$(engine_image)" || die "an engine of our own needs its image on this computer: set ENGINE_IMAGE to one \
you built or loaded (docker images lists them)"
    log_info "The engine needs its image, about 10 GB of disk for its models, and a graphics card with 8 GB of memory or"
    log_info "more, or the CPU, which is much slower."
    data="$(get_env_value CUTROOM_DATA_DIR)"
    models="$(get_env_value CUTROOM_ENGINE_MODELS_DIR)"
    models="${models:-$(prompt_user "Folder for the engine's models [$PWD/engine-models]: " "$PWD/engine-models")}"
    [[ "$models" == /* ]] || models="$PWD/${models#./}"
    [[ "$(realpath -m "$models")/" != "$(realpath -m "$data")/"* ]] \
        || die "keep the models outside the data folder ($data): a restore replaces everything in it"
    downloaded="$(get_env_value CUTROOM_ENGINE_DOWNLOADED_DIR)"
    [[ -n "$downloaded" ]] || downloaded="$(prompt_user \
        "Folder of models already downloaded, a Hugging Face cache, to copy from (Enter for none): " "")"
    [[ -z "$downloaded" || "$downloaded" == /* ]] || downloaded="$PWD/${downloaded#./}"
    [[ -z "$downloaded" || -d "$downloaded" ]] || die "there is no folder $downloaded (CUTROOM_ENGINE_DOWNLOADED_DIR)"
    card="$(engine_card)" || exit 1
    own_folder "$models" || true
    share_folder > /dev/null
    [[ -s "$(secret_path engine_secret)" ]] || write_secret engine_secret "$(generate_password 32)"
    remove_engine_overlays
    forget_engine
    add_overlay docker-compose.audio.yml
    add_overlay docker-compose.engine.yml
    if [[ -n "$card" ]]; then
        write_setting CUTROOM_ENGINE_GPU "$card"
        add_overlay docker-compose.engine-gpu.yml
    else
        unset_env_value CUTROOM_ENGINE_GPU
    fi
    write_setting ENGINE_IMAGE "$image"
    write_setting CUTROOM_ENGINE_MODELS_DIR "$models"
    [[ -z "$downloaded" ]] || write_setting CUTROOM_ENGINE_DOWNLOADED_DIR "$downloaded"
    write_setting CUTROOM_TRANSCRIBE_URL "$ENGINE_URL"
    set_env_value CUTROOM_TRANSCRIBE_KEY_FILE /data/secrets/engine_secret
    set_env_value CUTROOM_AUDIO_ENGINE_SHARE_DIR /scratch/opencutroom
    log_success "Audio engine: our own, $([[ -n "$card" ]] && echo "on card $card" || echo "on the CPU")"
    log_info "Install its models with ./opencutroom.sh engine-models (it lists sizes and licences and asks first)."
}

# setup_engine: --audio-engine shared|own|none, else what a person answers.
setup_engine() {
    local choice="${ENGINE_CHOICE:-}" url image=""
    local -a found
    log_header "Sound features (OpenTranscribe engine)"
    mapfile -t found < <(find_running engine)
    show_found "an audio engine" "${found[@]}"
    image="$(engine_image)" || image=""
    if [[ -z "$choice" ]]; then
        url="$(get_env_value CUTROOM_TRANSCRIBE_URL)"
        if has_overlay docker-compose.engine.yml || has_overlay docker-compose.engine-shared.yml || [[ -n "$url" ]]; then
            log_success "Set to $url"
            return 0
        fi
        if ! is_interactive; then
            log_info "Sound features are off. To use an engine: ./setup-opencutroom.sh --audio-engine shared|own"
            return 0
        fi
        log_info "shared: an engine several apps use, already running. own: one beside this app${image:+ ($image)}."
        [[ -n "$image" ]] || log_info "own is offered once ENGINE_IMAGE names an engine image on this computer."
        choice="$(prompt_user "Audio engine [shared/${image:+own/}none, Enter to decide later]: " "")"
    fi
    case "$choice" in
        "") log_info "Sound features stay off until an engine is set up." ;;
        shared) shared_engine ;;
        own) own_engine ;;
        none)
            remove_engine_overlays
            forget_engine
            log_info "Sound features are off."
            ;;
        *) die "--audio-engine takes shared, own or none, not $choice" ;;
    esac
}
