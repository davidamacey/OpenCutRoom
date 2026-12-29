#!/bin/bash
# Setup's suite services (scripts/suite.sh) and `./opencutroom.sh engine-models` on a copy of the project: what is found
# among running containers, what is joined, where the keys go, and what is never done to other projects. docker is a
# fake: nothing is started.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=scripts/common.sh
source "$ROOT/scripts/common.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
export DOCKER_LOG="$tmp/docker.log" ENGINE_MODELS="$tmp/project/engine-models"
PATH="$(tr ':' '\n' <<< "$PATH" | while read -r dir; do [[ -x "$dir/claude" ]] || printf '%s:' "$dir"; done)"
PATH="${PATH%:}"
fake_docker "$tmp/bin"
# `ps` lists $DOCKER_CONTAINERS (project|service|image|name|networks), `image inspect` finds $DOCKER_IMAGES, and the
# engine's model commands answer as the engine does. Everything else is the shared fake's.
mv "$tmp/bin/docker" "$tmp/bin/docker.shared"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
case "$*" in
    "ps "*) echo "$*" >> "$DOCKER_LOG" && printf '%s\n' "${DOCKER_CONTAINERS:-}" ;;
    "image inspect "*) [[ " ${DOCKER_IMAGES:-} " == *" $3 "* ]] ;;
    "compose config --images"*) echo "davidamacey/opencutroom:${VERSION:-dev}" ;;
    # The copy step runs here for real, with the container's folders as the host's.
    "compose "*" --entrypoint sh engine-models "*)
        echo "$*" >> "$DOCKER_LOG"
        while [[ "$1" != engine-models ]]; do
            [[ "$1" != -v ]] || host="${2%:/downloaded:ro}"
            shift
        done
        shift
        sed -e "s|/models/engine|$ENGINE_MODELS|g" -e "s|/downloaded|$host|g" | sh "$@"
        exit
        ;;
    "compose "*" engine-models "*)
        echo "$*" >> "$DOCKER_LOG"
        args="$*"
        args="${args#*engine-models }"
        case "$args" in
            "list --stack openaudio --all --describe")
                printf 'asr-native\ttranscription\t1600000000\n'
                printf 'align\tword_align\t400000000\n'
                printf 'diar\tspeakers\t30000000\n'
                printf 'terms\tnoise_removal\t5000000\tnon-commercial\n'
                ;;
            "list --stack openaudio --all --optional --describe")
                printf 'extra\tevents\t100\n'
                printf 'prompts\tseparation\t900\n'
                ;;
            "list --stack openaudio --all --gated --describe")
                printf 'locked\tlic@abc123\tpending\tpresent\temotion\t2000\n'
                printf 'splitter\tsplit-lic@def456\tpending\tabsent\tseparation\t5000\tcustom-terms\n'
                ;;
            "list --stack openaudio --capability separation --describe") printf 'prompts\tseparation\t900\n' ;;
            # As the engine does: the set's folder is made, then the first file it lacks is fetched. An address that is
            # none is refused by name.
            "pull --set splitter" | "pull --set prompts")
                name="${args##* }"
                mkdir -p "$ENGINE_MODELS/$name-files/$name-1"
                for file in LICENSE sub/weights.pt; do
                    [[ "$(cat "$ENGINE_MODELS/$name-files/$name-1/$file" 2> /dev/null)" != "whole $file" ]] || continue
                    if [[ "$*" == *HF_ENDPOINT=* ]]; then
                        address="$*"
                        address="${address#*HF_ENDPOINT=}"
                        echo "download of ${address%% *}/maker/$name/resolve/$name-1/$file: builder error" >&2
                        exit 1
                    fi
                    echo "$name $file" >> "$DOCKER_LOG.fetched"
                done
                ;;
            "list --stack openaudio --capability transcription --capability word_align --capability speakers --capability events --capability noise_removal --describe")
                printf 'asr-native\ttranscription\t1600000000\n'
                printf 'align\tword_align\t400000000\n'
                printf 'diar\tspeakers\t30000000\n'
                ;;
            "list --stack openaudio --capability noise_removal --describe")
                printf 'terms\tnoise_removal\t5000000\tnon-commercial\n'
                ;;
            # An engine from before the command answers as clap does.
            "export-encoder --help") [[ -z "${OLD_ENGINE:-}" ]] || exit 2 ;;
            "status --stack openaudio --all")
                for set in asr-native align diar terms extra locked prompts splitter; do
                    state=not_installed
                    [[ " ${INSTALLED:-} " != *" $set "* ]] || state=verified
                    # What an update of the engine leaves of a set that was installed before it.
                    [[ " ${STALE:-} " != *" $set "* ]] || state=stale
                    [[ " ${UNVERIFIED:-} " != *" $set "* ]] || state=unverified
                    [[ " ${FAILED:-} " != *" $set "* ]] || state=failed
                    printf '%s\t%s\t\n' "$set" "$state"
                done
                exit 1
                ;;
        esac
        ;;
    *) exec "${0%/*}/docker.shared" "$@" ;;
esac
FAKE
chmod +x "$tmp/bin/docker"
project="$tmp/project"
project_copy "$project"
: > "$project/Dockerfile"
env_file="$project/.env"

unset COMPOSE_FILE COMPOSE_PROJECT_NAME CUTROOM_PASSWORD CUTROOM_PASSWORD_FILE CUTROOM_DATA_DIR CUTROOM_MEDIA_DIR \
    CUTROOM_SUITE_NETWORK NO_GPU DOCKER_NETWORKS DOCKER_IMAGES VERSION ENGINE_IMAGE CUTROOM_OPENPROCESSOR_URL \
    CUTROOM_OPENPROCESSOR_KEY CUTROOM_TRANSCRIBE_URL SETUP_OPENPROCESSOR_KEY SETUP_OPENPROCESSOR_WRITE_KEY \
    CUTROOM_OPENSPEAKERS_URL CUTROOM_OPENSPEAKERS_KEY SETUP_OPENSPEAKERS_KEY \
    SETUP_ENGINE_SECRET_FILE SETUP_ENGINE_GPU INSTALLED STALE UNVERIFIED FAILED DOCKER_CONTAINERS CUTROOM_ENGINE_MODELS_DIR CUTROOM_ENGINE_DOWNLOADED_DIR

op='op-one|api|op-local/openprocessor:0.8.0|op-one-api-1|other_net,op-one_op_net'
op_two='op-two|api|davidamacey/openprocessor-server:v0.7.0|op-two-api-1|op-two_default'
test_stack='otfresh-9|api|otfresh-9/openprocessor:latest|otfresh-9-api-1|otfresh-9_default'
voices='open_speakers|backend|open_speakers-backend:latest|open_speakers-backend|chat_net,open_speakers_default'
voices_two='sp2|backend|davidamacey/openspeakers-backend:v0.3.0|sp2-backend|sp2_default'
voices_worker='open_speakers|worker|open_speakers-worker:latest|open_speakers-worker|open_speakers_default'
ours='opencutroom|ot-engine|engine:local|opencutroom-ot-engine|opencutroom_engine'
shared='ot-shared|ot-engine|davidamacey/opentranscribe-engine:v0.7.0|ot-shared-ot-engine-1|ot-engine-shared'

# setup [VAR=VALUE...] -- [OPTIONS...]: a run with --yes, so nobody can be asked; sets $status and $output.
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
fresh() {
    rm -rf "$env_file" "${project:?}/data" "${project:?}/audio-share" "${project:?}/engine-models"
}
value() { get_env_value "$1" "$env_file"; }
files() { value COMPOSE_FILE; }
changed_others() {
    grep -E '^(stop|start|restart|rm|kill|network (connect|disconnect|create|rm)|run|exec|pull|update) ' \
        "$DOCKER_LOG" || true
}

fresh
setup NO_GPU=1 --
check "with nothing running setup succeeds" 0 "$status"
check "and joins nothing" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
check_contains "it says how to add the library later" "Settings" "$output"

fresh
setup NO_GPU=1 DOCKER_CONTAINERS="$op"$'\n'"$test_stack"$'\n'"$ours" --
check_contains "a running library is shown" "op-one-api-1" "$output"
check_contains "with the option that joins it" "--openprocessor op-one-api-1" "$output"
check "not interactive, it is not joined" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
check "nor its address written" "" "$(value CUTROOM_OPENPROCESSOR_URL)"
check "a test stack is not offered" "" "$(grep otfresh <<< "$output" || true)"
check "nor our own engine" "" "$(grep opencutroom-ot-engine <<< "$output" || true)"
check "and no other project's container is touched" "" "$(changed_others)"

secret_read=op_read_1234567890
secret_write=op_write_0987654321
fresh
setup NO_GPU=1 DOCKER_CONTAINERS="$op"$'\n'"$test_stack" SETUP_OPENPROCESSOR_KEY="$secret_read" \
    SETUP_OPENPROCESSOR_WRITE_KEY="$secret_write" -- --openprocessor auto
check "--openprocessor auto joins the one library" 0 "$status"
check "its overlay is added" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.openprocessor.yml "$(files)"
check "with the network of its own project" op-one_op_net "$(value CUTROOM_OPENPROCESSOR_NETWORK)"
check "and its container as the address" http://op-one-api-1:8000 "$(value CUTROOM_OPENPROCESSOR_URL)"
check "the key is named as a file" /data/secrets/openprocessor_key "$(value CUTROOM_OPENPROCESSOR_KEY_FILE)"
check "the write key too" /data/secrets/openprocessor_write_key "$(value CUTROOM_OPENPROCESSOR_WRITE_KEY_FILE)"
check "the key file holds the key" "$secret_read" "$(cat "$project/data/secrets/openprocessor_key")"
check "and is private" 600 "$(stat -c %a "$project/data/secrets/openprocessor_key")"
check "as is the write key's" 600 "$(stat -c %a "$project/data/secrets/openprocessor_write_key")"
check "no key is printed" "" "$(grep -F -e "$secret_read" -e "$secret_write" <<< "$output" || true)"
check "nor put in .env" "" "$(grep -F -e "$secret_read" -e "$secret_write" "$env_file" || true)"
check "nor on a command line" "" "$(grep -F -e "$secret_read" -e "$secret_write" "$DOCKER_LOG" || true)"
check_contains "the two read scopes are named" "library.read and curation.read" "$output"
check_contains "and the write scopes" "curation.read, library.write and curation.write" "$output"

setup NO_GPU=1 DOCKER_CONTAINERS="$op"$'\n'"$op_two" -- --openprocessor auto
check "two libraries are not picked between" 1 "$status"
check_contains "both are named" "op-two-api-1" "$output"
setup NO_GPU=1 DOCKER_CONTAINERS="$op"$'\n'"$op_two" -- --openprocessor op-two-api-1
check "one named of two is joined" http://op-two-api-1:8000 "$(value CUTROOM_OPENPROCESSOR_URL)"
check "a key does not follow to another library" "" "$(value CUTROOM_OPENPROCESSOR_KEY_FILE)"
setup NO_GPU=1 -- --openprocessor http://library.example:8000
check "an address needs no network" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
check "and is written" http://library.example:8000 "$(value CUTROOM_OPENPROCESSOR_URL)"
setup NO_GPU=1 -- --openprocessor none
check "none takes the address out" "" "$(value CUTROOM_OPENPROCESSOR_URL)"
setup NO_GPU=1 DOCKER_CONTAINERS="$test_stack" -- --openprocessor otfresh-9-api-1
check "a test stack cannot be named either" 1 "$status"
setup NO_GPU=1 -- --env-only --openprocessor auto
check "the suite options need Docker" 1 "$status"

fresh
setup NO_GPU=1 DOCKER_CONTAINERS="$voices"$'\n'"$voices_worker" --
check_contains "a running OpenSpeakers is shown" "--openspeakers open_speakers-backend" "$output"
check "and not its workers" "" "$(grep open_speakers-worker <<< "$output" || true)"
check "nor joined unasked" "" "$(value CUTROOM_OPENSPEAKERS_URL)"
setup NO_GPU=1 DOCKER_CONTAINERS="$voices"$'\n'"$voices_worker" -- --openspeakers auto
check "--openspeakers auto joins the one that is running" 0 "$status"
check "its overlay is added" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.openspeakers.yml "$(files)"
check "with the network of its own project" open_speakers_default "$(value CUTROOM_OPENSPEAKERS_NETWORK)"
check "and its container as the address" http://open_speakers-backend:8080 "$(value CUTROOM_OPENSPEAKERS_URL)"
check "it has no key of its own, so none is written" "" "$(value CUTROOM_OPENSPEAKERS_KEY_FILE)"
check "and no other project's container is touched for it" "" "$(changed_others)"
setup NO_GPU=1 DOCKER_CONTAINERS="$voices" SETUP_OPENSPEAKERS_KEY="$secret_read" --
check "a key for a proxy in front is kept as a file" /data/secrets/openspeakers_key \
    "$(value CUTROOM_OPENSPEAKERS_KEY_FILE)"
check "which holds it" "$secret_read" "$(cat "$project/data/secrets/openspeakers_key")"
check "and it is not printed" "" "$(grep -F "$secret_read" <<< "$output" || true)"
setup NO_GPU=1 DOCKER_CONTAINERS="$voices"$'\n'"$voices_two" -- --openspeakers auto
check "two are not picked between" 1 "$status"
setup NO_GPU=1 DOCKER_CONTAINERS="$voices" -- --openspeakers gone
check_contains "a name that is not running says which service" "no running OpenSpeakers matches gone" "$output"
setup NO_GPU=1 -- --openspeakers http://voices.example:8080
check "an address of OpenSpeakers needs no network" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
check "and it is written" http://voices.example:8080 "$(value CUTROOM_OPENSPEAKERS_URL)"
check "the key does not follow to it" "" "$(value CUTROOM_OPENSPEAKERS_KEY_FILE)"
setup NO_GPU=1 -- --openspeakers none
check "none takes it out" "" "$(value CUTROOM_OPENSPEAKERS_URL)"
setup NO_GPU=1 -- --env-only --openspeakers auto
check "--openspeakers needs Docker too" 1 "$status"

fresh
setup NO_GPU=1 DOCKER_CONTAINERS="$shared" DOCKER_NETWORKS=ot-engine-shared --
check_contains "a running engine is shown" "ot-shared-ot-engine-1" "$output"
check "and not joined unasked" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
setup NO_GPU=1 DOCKER_CONTAINERS="$shared" -- --audio-engine shared
check "a shared engine without its network is refused" 1 "$status"
check_contains "and names the network" ot-engine-shared "$output"
setup NO_GPU=1 DOCKER_CONTAINERS="$shared" DOCKER_NETWORKS=ot-engine-shared -- --audio-engine shared
check "a shared engine is joined" 0 "$status"
check "with the sound and network overlays" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.audio.yml:docker-compose.engine-shared.yml "$(files)"
check "as a client of its own" opencutroom "$(value CUTROOM_TRANSCRIBE_CLIENT)"
check "with that client's secret file" /data/secrets/engine_client "$(value CUTROOM_TRANSCRIBE_CLIENT_SECRET_FILE)"
check "at the engine's shared address" http://ot-engine:8710 "$(value CUTROOM_TRANSCRIBE_URL)"
check "and its own scratch folder" /scratch/clients/opencutroom "$(value CUTROOM_AUDIO_ENGINE_SHARE_DIR)"
check "shared from a folder here" "$project/audio-share" "$(value CUTROOM_AUDIO_SHARE_HOST_DIR)"
client="$(cat "$project/data/secrets/engine_client")"
check "a secret of 32 or more characters is made" yes "$( ((${#client} >= 32)) && echo yes)"
check "and is private" 600 "$(stat -c %a "$project/data/secrets/engine_client")"
check "and not printed" "" "$(grep -F "$client" <<< "$output" || true)"
check_contains "the stanza to add is printed" '[[auth.clients]]' "$output"
check_contains "with our name" 'name = "opencutroom"' "$output"
check "no internal secret is named" "" "$(value CUTROOM_TRANSCRIBE_KEY_FILE)"

fresh
printf 'x%.0s' {1..40} > "$tmp/ot_engine_internal_secret"
setup NO_GPU=1 DOCKER_NETWORKS=ot-engine-shared SETUP_ENGINE_SECRET_FILE="$tmp/ot_engine_internal_secret" \
    -- --audio-engine shared
check "the engine's internal secret is not taken" 1 "$status"
check "nor copied" no "$([[ -e "$project/data/secrets/engine_client" ]] && echo yes || echo no)"

fresh
setup NO_GPU=1 -- --audio-engine own
check "our own engine needs an image that is here" 1 "$status"
check_contains "and says which setting names it" ENGINE_IMAGE "$output"
setup NO_GPU=1 ENGINE_IMAGE=engine:local DOCKER_IMAGES=engine:local -- --audio-engine own
check "with the image it is set up" 0 "$status"
check "with the sound and engine overlays" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.audio.yml:docker-compose.engine.yml "$(files)"
check_contains "the disk it needs is said first" "10 GB" "$output"
check_contains "and the card memory" "8 GB" "$output"
check "its secret is named as a file" /data/secrets/engine_secret "$(value CUTROOM_TRANSCRIBE_KEY_FILE)"
check "and is private" 600 "$(stat -c %a "$project/data/secrets/engine_secret")"
check "the models are outside the data folder" "$project/engine-models" "$(value CUTROOM_ENGINE_MODELS_DIR)"
check "and the folder is made" yes "$([[ -d "$project/engine-models" ]] && echo yes)"
check "nothing is downloaded by setup" "" "$(grep -E 'engine-models|compose pull [^a]' "$DOCKER_LOG" || true)"
own_secret="$(cat "$project/data/secrets/engine_secret")"
setup ENGINE_IMAGE=engine:local DOCKER_IMAGES=engine:local SETUP_ENGINE_GPU=1 -- --audio-engine own
check "a chosen card adds the GPU overlay after the engine's" \
    docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml:docker-compose.gpu.yml:docker-compose.audio.yml:docker-compose.engine.yml:docker-compose.engine-gpu.yml \
    "$(files)"
check "and names that card" 1 "$(value CUTROOM_ENGINE_GPU)"
check "a second run keeps the secret" "$own_secret" "$(cat "$project/data/secrets/engine_secret")"
set_env_value CUTROOM_ENGINE_MODELS_DIR "$project/data/models" "$env_file"
setup NO_GPU=1 DOCKER_IMAGES=engine:local -- --audio-engine own
check "models inside the data folder are refused: a restore replaces it" 1 "$status"
setup NO_GPU=1 -- --audio-engine none
check "none takes the engine out" docker-compose.yml:docker-compose.prod.yml:docker-compose.postgres.yml "$(files)"
check "and its address" "" "$(value CUTROOM_TRANSCRIBE_URL)"
check "and no empty secret-file setting is left, which would stop the start" "" \
    "$(grep -E '^CUTROOM_[A-Z_]*_FILE=$' "$env_file" || true)"
setup -- --audio-engine sideways
check "an unknown engine choice is refused" 1 "$status"

# Run by a user other than the containers', as on a CI runner: warned, not stopped.
mkdir -p "$tmp/other-user"
printf '#!/bin/bash\necho 1001\n' > "$tmp/other-user/stat"
chmod +x "$tmp/other-user/stat"
fresh
setup NO_GPU=1 PATH="$tmp/other-user:$PATH" SETUP_OPENPROCESSOR_KEY="$secret_read" ENGINE_IMAGE=engine:local \
    DOCKER_IMAGES=engine:local -- --openprocessor http://library.example:8000 --audio-engine own
check "another user's folders are a warning, not a failure" 0 "$status"
check_contains "with the fix" "sudo install -d -o 1000" "$output"
check "and the setup is still written" /data/secrets/openprocessor_key "$(value CUTROOM_OPENPROCESSOR_KEY_FILE)"

fresh
setup NO_GPU=1 -- --env-only
set_env_value CUTROOM_DATA_DIR ./data "$env_file"
set_env_value CUTROOM_ENGINE_MODELS_DIR "$project/data/../data/models" "$env_file"
setup NO_GPU=1 ENGINE_IMAGE=engine:local DOCKER_IMAGES=engine:local -- --audio-engine own
check "however the two paths are written" 1 "$status"
check_contains "it says why" "outside the data folder" "$output"

# The gate overlay stays last.
fresh
setup NO_GPU=1 -- --env-only
set_env_value COMPOSE_FILE docker-compose.yml:docker-compose.gate.yml "$env_file"
setup NO_GPU=1 DOCKER_CONTAINERS="$op" -- --openprocessor auto
check "an added overlay goes before the gate's" \
    docker-compose.yml:docker-compose.openprocessor.yml:docker-compose.gate.yml "$(files)"

# manage [VAR=VALUE...] -- ARGS...: a run of opencutroom.sh.
manage() {
    local vars=()
    while [[ "$1" != -- ]]; do
        vars+=("$1")
        shift
    done
    shift
    : > "$DOCKER_LOG"
    status=0
    output="$(env "${vars[@]}" bash "$project/opencutroom.sh" "$@" 2>&1 < /dev/null)" || status=$?
}
steps() { sed -n 's/.* engine-models \(pull\|convert\|export-whisper\|export-encoder\|verify\|accept\) /\1 /p' "$DOCKER_LOG" | grep -v -- --help || true; }

fresh
setup NO_GPU=1 -- --env-only
manage X=1 -- engine-models
check "without our own engine there are no models to install" 1 "$status"
setup NO_GPU=1 ENGINE_IMAGE=engine:local DOCKER_IMAGES=engine:local -- --audio-engine own
manage X=1 -- engine-models --list
check "the list succeeds" 0 "$status"
check_contains "with sizes" "1.6GB" "$output"
check_contains "licence marks" "non-commercial" "$output"
check_contains "licences to accept" "lic@abc123" "$output"
check "and downloads nothing" "" "$(steps)"
manage X=1 -- engine-models
check "with nobody to ask nothing is downloaded" "" "$(steps)"
check "and it fails" 1 "$status"
manage X=1 -- engine-models --yes
check "--yes installs the default sets" 0 "$status"
check "words, word times and speakers, each pulled, converted and verified" \
    $'pull --set asr-native\nconvert --set asr-native\nexport-whisper --model asr\nverify --set asr-native\npull --set align\nconvert --set align\nexport-encoder --set align --device cpu\nverify --set align\npull --set diar\nconvert --set diar\nexport-encoder --set diar --device cpu\nverify --set diar' \
    "$(steps)"
manage OLD_ENGINE=1 -- engine-models --yes diar
check "an engine without that export needs none" $'pull --set diar\nconvert --set diar\nverify --set diar' "$(steps)"
manage INSTALLED="asr-native align diar" -- engine-models --yes
check "what is installed is not fetched again, only made ready for the engine's device" \
    $'export-encoder --set align --device cpu\nexport-encoder --set diar --device cpu' "$(steps)"
own_gpu="$(value COMPOSE_FILE)"
set_env_value COMPOSE_FILE "$own_gpu:docker-compose.engine-gpu.yml" "$env_file"
manage X=1 -- engine-models --yes diar
check_contains "on a card it is made for the card" "export-encoder --set diar --device cuda" "$(steps)"
set_env_value COMPOSE_FILE "$own_gpu" "$env_file"
# After an update of the engine, what was installed before is prepared again, not only the default sets.
manage INSTALLED="asr-native align diar" STALE=extra UNVERIFIED="terms splitter" -- engine-models --yes
check "an update's left-over sets are prepared again" 0 "$status"
check_contains "one this engine counts as stale" "verify --set extra" "$(steps)"
check_contains "one it has not verified, restricted or not" "verify --set terms" "$(steps)"
check "and one whose licence waits is left for its own name" "" "$(steps | grep splitter || true)"
manage INSTALLED="asr-native align diar" FAILED=extra -- engine-models --yes
check_contains "and one that was pulled and never converted" "convert --set extra" "$(steps)"
manage STALE=extra -- engine-models --yes diar
check "a named run prepares only what is named" "" "$(steps | grep extra || true)"
manage X=1 -- engine-models --yes noise_removal
check_contains "a restricted model that is named is installed, and said to be restricted" non-commercial "$output"
check_contains "by its own steps" "pull --set terms" "$(steps)"
manage X=1 -- engine-models --yes locked
check "--yes accepts no licence" 1 "$status"
check "and downloads nothing without it" "" "$(steps)"
manage X=1 -- engine-models --yes locked --accept-licence lic@abc123
check "the exact licence named is recorded first" "accept --set locked --accept-licence lic@abc123" \
    "$(steps | head -n 1)"
check_contains "and then installed" "verify --set locked" "$(steps)"
manage X=1 -- engine-models --yes nothing-like-this
check "an unknown name is refused" 1 "$status"

# Separation is a licensed model and the encoder of its prompts: one without the other does nothing.
manage X=1 -- engine-models --yes separation
check "separation by name asks for a licensed set" 1 "$status"
check "and does not install half of it" "" "$(steps)"
manage X=1 -- engine-models --yes splitter --accept-licence split-lic@def456
check_contains "a separation model brings the encoder of its prompts" "verify --set prompts" "$(steps)"

# Models that are already on this computer, in a Hugging Face cache, are copied and not downloaded.
cache="$tmp/hf"
cached() {
    mkdir -p "$cache/hub/models--maker--$1/blobs" "$cache/hub/models--maker--$1/snapshots/$1-1/$(dirname "$2")"
    printf '%s' "$3" > "$cache/hub/models--maker--$1/blobs/${2//\//-}"
    ln -sr "$cache/hub/models--maker--$1/blobs/${2//\//-}" "$cache/hub/models--maker--$1/snapshots/$1-1/$2"
}
cached splitter LICENSE "whole LICENSE"
cached splitter sub/weights.pt "whole sub/weights.pt"
cached prompts LICENSE "whole LICENSE"
cached prompts sub/weights.pt "damaged"
before="$(cd "$cache" && find . -printf '%p %s %T@ %l\n' | sort)"
setup NO_GPU=1 DOCKER_IMAGES=engine:local CUTROOM_ENGINE_DOWNLOADED_DIR="$tmp/nowhere" -- --audio-engine own
check "a folder of downloaded models that is not there is refused" 1 "$status"
setup NO_GPU=1 DOCKER_IMAGES=engine:local CUTROOM_ENGINE_DOWNLOADED_DIR="$cache" -- --audio-engine own
check "a folder that is there is taken" 0 "$status"
check "and kept in .env" "$cache" "$(value CUTROOM_ENGINE_DOWNLOADED_DIR)"
rm -rf "$DOCKER_LOG.fetched" "${ENGINE_MODELS:?}"
mkdir "$ENGINE_MODELS"
manage X=1 -- engine-models --yes splitter --accept-licence split-lic@def456
check "a set in the folder installs" 0 "$status"
check "with nothing of it downloaded, and what is damaged downloaded" "prompts sub/weights.pt" \
    "$(cat "$DOCKER_LOG.fetched" 2> /dev/null)"
check "its files are in the engine's folder, as files" "whole sub/weights.pt" \
    "$([[ -L "$ENGINE_MODELS/splitter-files/splitter-1/sub/weights.pt" ]] \
        || cat "$ENGINE_MODELS/splitter-files/splitter-1/sub/weights.pt" 2> /dev/null)"
check "the licence can be read before it is accepted" yes \
    "$(awk '/snapshots.*LICENSE/ { copied = 1 } / accept --set splitter/ { print copied ? "yes" : "no" }' \
        "$DOCKER_LOG")"
check "the folder itself is left as it was" "$before" "$(cd "$cache" && find . -printf '%p %s %T@ %l\n' | sort)"
rm -rf "${ENGINE_MODELS:?}" "$DOCKER_LOG.fetched"
mkdir "$ENGINE_MODELS"
manage X=1 -- engine-models --yes diar
check "a set the folder does not have is installed as ever" 0 "$status"
(cd "$project" && unset_env_value CUTROOM_ENGINE_DOWNLOADED_DIR)

# The engine says what it will not serve by the stack it is: the model job has to be the engine's own.
check "the engine and its model job name one stack" 2 \
    "$(grep -c '^      OT_ENGINE__STACK__NAME: openaudio$' "$ROOT/docker-compose.engine.yml")"

manage DOCKER_PS="app running healthy" -- health
check "health succeeds" 0 "$status"
check_contains "and asks the app about the services" "compose exec -T app cutroom services" "$(cat "$DOCKER_LOG")"
finish
