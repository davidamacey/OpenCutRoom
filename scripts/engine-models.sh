# shellcheck shell=bash
# `./opencutroom.sh engine-models`: the models of OpenCutRoom's own audio engine. Source it after scripts/common.sh.
# The work is the engine's own `models` command in a one-off container (docker-compose.engine.yml), which knows the
# sets, their pinned files and their licences; the steps follow OpenAudio's scripts/engine-models.sh. A licensed or
# use-restricted set is installed only when it is named.

# What a video editor needs: words, their times measured on the sound (cuts are made at them), who speaks, and the
# small models behind sound events and noise removal. A set with a licence to accept or a restricted use is never among the defaults.
DEFAULT_CAPABILITIES=(transcription word_align speakers events noise_removal)

# Only the engine's answer is on stdout.
models_command() {
    docker compose --profile tools run --rm --no-deps -T engine-models "$@" < /dev/null
}

# Sets CATALOG (set, capabilities, bytes, restricted use, licence token, accepted|pending; `-` when unused) and STATES
# (set, state).
read_catalog() {
    local plain optional gated code=0
    plain="$(models_command list --stack openaudio --all --describe)" || die "the engine image could not list its models"
    optional="$(models_command list --stack openaudio --all --optional --describe)" || die "could not list its models"
    gated="$(models_command list --stack openaudio --all --gated --describe)" || die "could not list its models"
    CATALOG="$({
        printf '%s\n%s\n' "$plain" "$optional" \
            | awk -F'\t' -v OFS='\t' 'NF { print $1, $2, $3, ($4 == "" ? "-" : $4), "-", "-" }'
        awk -F'\t' -v OFS='\t' 'NF { print $1, $5, $6, ($7 == "" ? "-" : $7), $2, $3 }' <<< "$gated"
    } | sort -u)"
    # Exit 1 only says that a set is not installed.
    STATES="$(models_command status --stack openaudio --all)" || code=$?
    [[ "$code" -le 1 && -n "$STATES" ]] || die "the engine image could not say which models are installed"
}

field() { awk -F'\t' -v s="$1" -v n="$2" '$1 == s { print $n; exit }' <<< "$CATALOG"; }
state_of() { awk -F'\t' -v s="$1" '$1 == s { print $2; exit }' <<< "$STATES"; }

# describe SET: its size, what it does, its licence and whether it is here.
describe() {
    local use token
    use="$(field "$1" 4)" token="$(field "$1" 5)"
    printf '%s: %s, %s%s%s, %s\n' "$1" "$(numfmt --to=si --suffix=B "$(field "$1" 3)")" "$(field "$1" 2)" \
        "$([[ "$use" == - ]] || printf ', %s' "$use")" \
        "$([[ "$token" == - ]] || printf ', licence %s (%s)' "$token" "$(field "$1" 6)")" \
        "$(state_of "$1")"
}

# The sets a new install of the capabilities takes, without those whose use is restricted.
default_sets() {
    local name capability args=()
    for capability in "$@"; do args+=(--capability "$capability"); done
    while IFS=$'\t' read -r name _; do
        [[ -z "$name" || "$(field "$name" 4)" != - ]] || printf '%s\n' "$name"
    done <<< "$(models_command list --stack openaudio "${args[@]}" --describe)"
}

# The sets that were installed and that this engine will not load as they are: after an update of the engine it calls
# them stale, unverified or, with files missing that it now wants, failed. One whose licence is not accepted waits for
# its own name.
left_over_sets() {
    local name state
    while IFS=$'\t' read -r name state _; do
        [[ "$state" != @(stale|unverified|failed) || "$(field "$name" 6)" == pending ]] || printf '%s\n' "$name"
    done <<< "$STATES"
}

# The sets without a licence that do SEPARATION's work beside a licensed one: the encoder of its prompts.
separation_helpers() { models_command list --stack openaudio --capability separation --describe | cut -f1; }

# named_sets NAME: a set's own name (and what it cannot work without), else the sets of the capability of that name.
named_sets() {
    local sets
    if [[ -n "$(field "$1" 1)" ]]; then
        printf '%s\n' "$1"
        [[ "$(field "$1" 2)" != separation || "$(field "$1" 5)" == - ]] || separation_helpers
        return 0
    fi
    [[ "$1" != separation ]] \
        || die "separation needs a model with a licence: name its set (./opencutroom.sh engine-models --list)"
    grep -qE "(^|,)$1(,|$)" <<< "$(cut -f2 <<< "$CATALOG")" \
        || die "the engine has no model set or capability called $1 (./opencutroom.sh engine-models --list)"
    sets="$(models_command list --stack openaudio --capability "$1" --describe | cut -f1)"
    [[ -n "$sets" ]] || die "$1 needs a licence: name its set (./opencutroom.sh engine-models --list)"
    printf '%s\n' "$sets"
}

# The folder of models that are already on this computer, as a Hugging Face cache: the one in .env or its hub/. Nothing
# when none is set.
downloaded_folder() {
    local folder
    folder="$(get_env_value CUTROOM_ENGINE_DOWNLOADED_DIR)"
    [[ -n "$folder" ]] || return 0
    [[ -d "$folder" ]] || die "CUTROOM_ENGINE_DOWNLOADED_DIR in .env is not a folder: $folder"
    [[ ! -d "$folder/hub" ]] || folder="$folder/hub"
    printf '%s\n' "$folder"
}

# take_downloaded SET FOLDER: copies what FOLDER has of the set to where the engine looks for it, so that it is not
# downloaded again. True once the set is whole. The engine alone knows a set's files: asked to fetch from an address that is none, it names the
# next one it lacks, by the repository, commit and file name that a Hugging Face cache also uses
# (https://huggingface.co/docs/huggingface_hub/guides/manage-cache). It checks every copy against its pinned hash; one
# that differs, like one that is not in FOLDER, is left for the download. FOLDER is mounted read-only.
take_downloaded() {
    local name="$1" folder="$2" said from last="" nowhere=file:///downloaded
    local -a job=(docker compose --profile tools run --rm --no-deps -T)
    while [[ -n "$folder" ]]; do
        said="$("${job[@]}" -e "HF_ENDPOINT=$nowhere" engine-models pull --set "$name" 2>&1 < /dev/null)" && return 0
        [[ "$said" =~ download\ of\ $nowhere/([^[:space:]]+)/resolve/([^/[:space:]]+)/([^:[:space:]]+): ]] || return 1
        from="models--${BASH_REMATCH[1]//\//--}/snapshots/${BASH_REMATCH[2]}/${BASH_REMATCH[3]}"
        [[ "$from" != "$last" && -f "$folder/$from" ]] || return 1
        last="$from"
        log_info "Copying ${BASH_REMATCH[3]} of $name from $folder"
        # The engine has made the set's folder, named by the commit.
        "${job[@]}" -v "$folder:/downloaded:ro" --entrypoint sh engine-models \
            -eus -- "$from" "${BASH_REMATCH[2]}" "${BASH_REMATCH[3]}" >&2 << 'COPY' || {
set -- "$1" "$3" /models/engine/*/"$2"
[ $# -eq 3 ]
[ -d "$3" ]
mkdir -p "$(dirname "$3/$2")"
cp -L "/downloaded/$1" "$3/$2.copying"
mv "$3/$2.copying" "$3/$2"
COPY
                log_warn "Could not copy it: it is downloaded instead"
                return 1
            }
    done
    return 1
}

# accept_licence SET TOKEN: recorded by the engine before anything is downloaded. Never accepted by --yes.
accept_licence() {
    local name="$1" token="$2"
    [[ "$(field "$name" 6)" == pending ]] || return 0
    if [[ -n "$token" && "$token" == "$(field "$name" 5)" ]]; then
        models_command accept --set "$name" --accept-licence "$token" >&2
    elif is_interactive; then
        docker compose --profile tools run --rm --no-deps engine-models accept --set "$name" >&2 < /dev/tty
    else
        die "$name has a licence to accept: read it, then pass --accept-licence $(field "$name" 5)"
    fi || die "the licence of $name was not accepted; nothing was downloaded"
}

# export_set SET: writes the set in the layout the engine loads. Text, alignment and gender sets have one per kind of
# device, so this also follows a switch between the CPU and a card; the engine does nothing where there is nothing to do.
export_set() {
    local device=cpu
    if [[ "$1" == *-native ]]; then
        models_command export-whisper --model "${1%-native}" >&2
        return
    fi
    # An engine from before 0.8.0 loads these sets as they were pulled and has no such command.
    models_command export-encoder --help > /dev/null 2>&1 || return 0
    ! has_overlay docker-compose.engine-gpu.yml || device=cuda
    models_command export-encoder --set "$1" --device "$device" >&2
}

# install_set SET DOWNLOADED: the engine's own steps. Files that are there and whole are kept, so a second run goes on.
install_set() {
    local name="$1"
    log_info "Installing $name"
    take_downloaded "$name" "$2" || models_command pull --set "$name" >&2 || return 1
    models_command convert --set "$name" >&2 || return 1
    export_set "$name" || return 1
    models_command verify --set "$name" >&2
}

# engine_models [--list] [--yes] [--accept-licence TOKEN] [SET|CAPABILITY...]
engine_models() {
    local list=false yes=false token="" name found folder downloaded
    local -a names=() wanted=() ready=()
    while (($# > 0)); do
        case "$1" in
            --list) list=true ;;
            --yes | -y) yes=true ;;
            --accept-licence)
                [[ -n "${2:-}" ]] || die "--accept-licence needs the licence, as --list prints it"
                token="$2"
                shift
                ;;
            -*) die "unknown option for engine-models: $1" ;;
            *) names+=("$1") ;;
        esac
        shift
    done
    has_overlay docker-compose.engine.yml \
        || die "this instance has no engine of its own (./setup-opencutroom.sh --audio-engine own)"
    folder="$(get_env_value CUTROOM_ENGINE_MODELS_DIR)"
    [[ -d "$folder" ]] || die "CUTROOM_ENGINE_MODELS_DIR in .env is not a folder: ${folder:-unset}"
    downloaded="$(downloaded_folder)" || exit 1
    # For the engine's record of who accepted a licence.
    OT_OPERATOR="$(id -un)" OT_OPERATOR_HOST="$(hostname)"
    export OT_OPERATOR OT_OPERATOR_HOST
    read_catalog
    if [[ "$list" == true ]]; then
        while IFS=$'\t' read -r name _; do
            describe "$name"
        done <<< "$CATALOG"
        return 0
    fi
    if ((${#names[@]} == 0)); then
        found="$({
            default_sets "${DEFAULT_CAPABILITIES[@]}"
            left_over_sets
        } | awk '!seen[$0]++')"
    else
        found="$(for name in "${names[@]}"; do named_sets "$name" || exit 1; done)" || exit 1
    fi
    while IFS= read -r name; do
        [[ -n "$name" ]] || continue
        if [[ "$(state_of "$name")" != verified ]]; then
            wanted+=("$name")
        elif [[ "$name" != *-native ]]; then
            ready+=("$name")
        fi
    done <<< "$found"
    for name in "${ready[@]}"; do
        export_set "$name" || die "$name could not be made ready for the engine's device"
    done
    if ((${#wanted[@]} == 0)); then
        log_success "Already installed."
        return 0
    fi
    log_info "To download into $folder ($(df -Ph "$folder" | awk 'NR == 2 { print $4 }') free):"
    for name in "${wanted[@]}"; do log_info "  $(describe "$name")"; done
    [[ -z "$downloaded" ]] || log_info "What $downloaded has of them is copied, not downloaded."
    if [[ "$yes" != true ]]; then
        is_interactive || die "nothing downloaded: run this on a terminal, or add --yes"
        confirm "Download them now?" || die "nothing downloaded"
    fi
    # Every licence first: one that is refused stops the run before anything is fetched.
    for name in "${wanted[@]}"; do
        # Its licence, to be read.
        [[ "$(field "$name" 6)" != pending ]] || take_downloaded "$name" "$downloaded" || true
        accept_licence "$name" "$token"
    done
    for name in "${wanted[@]}"; do
        install_set "$name" "$downloaded" || die "$name was not installed; run this again, whole files are kept"
    done
    log_success "Installed. The running engine takes them up after ./opencutroom.sh restart"
}
