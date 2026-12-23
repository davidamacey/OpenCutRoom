#!/bin/bash
# Prove local generation end to end through cutroom's own routes: one picture and one short video, each made by
# Hearth, imported into a new engine project and downloaded again. This runs real GPU work (minutes).
#
#   CUTROOM_PASSWORD=... scripts/smoke_gen.sh
#
# Needs: cutroom running with the Hearth address and key set (Settings, or CUTROOM_HEARTH_URL and CUTROOM_HEARTH_KEY),
# Hearth up (run_openwebui: scripts/hearth.sh up), curl, jq and file.
#
#   CUTROOM_URL    cutroom's address (default http://127.0.0.1:5673)
#   SMOKE_I2V=1    start the video from the generated picture (image to video)
#   IMAGE_LIMIT_S  longest wait for the picture (default 1800: a cold model load alone takes about 300 s)
#   VIDEO_LIMIT_S  longest wait for the video (default 3600)
#
# Results land in .claude/tmp/gen-smoke/.
set -euo pipefail
umask 077

die() {
    echo "smoke_gen: $*" >&2
    exit 1
}

for tool in curl jq file; do
    command -v "$tool" > /dev/null || die "$tool is not installed"
done
[[ -n "${CUTROOM_PASSWORD:-}" ]] || die "set CUTROOM_PASSWORD"
export CUTROOM_PASSWORD

base="${CUTROOM_URL:-http://127.0.0.1:5673}"
base="${base%/}"
out="$(cd "$(dirname "$0")/.." && pwd)/.claude/tmp/gen-smoke"
mkdir -p "$out"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
jar="$work/cookies"

# api METHOD PATH [curl options...]: prints the body of a 2xx answer.
api() {
    local method="$1" path="$2" code
    shift 2
    code="$(curl -sS --max-time 120 -b "$jar" -c "$jar" -X "$method" -o "$work/body" -w '%{http_code}' \
        "$@" "$base$path")" || die "$method $path: no answer"
    [[ "$code" == 2* ]] || die "$method $path answered $code: $(head -c 500 "$work/body")"
    cat "$work/body"
}

post_json() {
    api POST "$1" -H 'Content-Type: application/json' --data-binary @-
}

# make_media KIND LIMIT_S BODY: queue a generation job, wait for it and print the media id.
make_media() {
    local kind="$1" limit="$2" body="$3" answer job id state line last=""
    answer="$(printf '%s' "$body" | post_json "/api/projects/$project/gen/$kind")"
    id="$(jq -er '.job.id' <<< "$answer")"
    local end=$((SECONDS + limit))
    while ((SECONDS < end)); do
        job="$(api GET "/api/jobs/$id")"
        state="$(jq -r '.state' <<< "$job")"
        line="$(jq -r '"\(.state) \((.progress * 100) | floor)% \(.message // "")"' <<< "$job")"
        [[ "$line" == "$last" ]] || echo "  $kind: $line" >&2
        last="$line"
        case "$state" in
            succeeded)
                jq -er '.result.media_id' <<< "$job"
                return
                ;;
            failed | cancelled) die "$kind job $state: $(jq -r '.error // "no reason given"' <<< "$job")" ;;
        esac
        sleep 5
    done
    api POST "/api/jobs/$id/cancel" > /dev/null
    die "$kind job was not done after ${limit} s"
}

# fetch_media ID NAME MIME_PREFIX: wait until the engine has read the file, download it and check its type.
fetch_media() {
    local id="$1" name="$2" want="$3" status type end=$((SECONDS + 300))
    while :; do
        status="$(api GET "/engine/api/projects/$project/media?mediaId=$id" | jq -er '.media[0].status')"
        [[ "$status" == ingesting ]] || break
        ((SECONDS < end)) || die "the engine was still reading $name after 300 s"
        sleep 2
    done
    [[ "$status" == ready ]] || die "the engine could not read $name (status $status)"
    api GET "/engine/api/media/$id/file" > "$out/$name"
    type="$(file --brief --mime-type "$out/$name")"
    [[ "$type" == "$want"* ]] || die "$name is $type, expected $want"
    if [[ "$name" != *.* ]]; then
        mv "$out/$name" "$out/$name.${type#*/}"
        name="$name.${type#*/}"
    fi
    echo "  $out/$name: $type, $(stat -c %s "$out/$name") bytes" >&2
}

echo "1. sign in at $base" >&2
jq -n '{password: env.CUTROOM_PASSWORD}' | post_json /auth/login > /dev/null

echo "2. models" >&2
models="$(api GET /api/gen/models)"
printf '%s\n' "$models" > "$out/models.json"
jq -e '.available' <<< "$models" > /dev/null || die "generation is off: $(jq -r '.reason' <<< "$models")"
need=t2v
[[ "${SMOKE_I2V:-}" == 1 ]] && need=i2v
pick() {
    jq -er --arg cap "$1" 'first(.items[] | select(.available and (.capabilities | index($cap)))) | .id' <<< "$models" \
        || die "no model can do $1 now: $(jq -c '[.items[] | {id, state, reason}]' <<< "$models")"
}
image_model="$(pick image)"
video_model="$(pick "$need")"
echo "  picture: $image_model, video: $video_model" >&2

echo "3. new project" >&2
created="$(jq -n --arg name "Generation smoke $(date +%F-%H%M%S)" '{name: $name}' | post_json /engine/api/projects)"
project="$(jq -er '.project.id' <<< "$created")"

echo "4. picture" >&2
body="$(jq -n --arg model "$image_model" \
    '{prompt: "A red barn on a green hill in morning light", model: $model, size: "1024x1024"}')"
image_id="$(make_media image "${IMAGE_LIMIT_S:-1800}" "$body")"
fetch_media "$image_id" picture image/

echo "5. video" >&2
body="$(jq -n --arg model "$video_model" --arg frame "${SMOKE_I2V:-}" --arg media "$image_id" \
    '{prompt: "The camera moves slowly toward a red barn on a green hill", model: $model, seconds: 2, size: "960x544"}
     + (if $frame == "1" then {from_frame: {media_id: $media, time: 0}} else {} end)')"
video_id="$(make_media video "${VIDEO_LIMIT_S:-3600}" "$body")"
fetch_media "$video_id" video.mp4 video/

jq -n --arg project "$project" --arg image "$image_id" --arg video "$video_id" \
    --arg image_model "$image_model" --arg video_model "$video_model" --argjson seconds "$SECONDS" \
    '{project: $project, image: {media_id: $image, model: $image_model}, video: {media_id: $video, model: $video_model},
      seconds: $seconds}' > "$out/result.json"
echo "OK: a picture and a video in ${SECONDS} s; see $out/result.json" >&2
