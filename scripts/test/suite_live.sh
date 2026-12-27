#!/bin/bash
# Gate S (docs/design/07_upstream_and_ai_media_plan.md, section 3): what can be checked on a set-up, running install
# without changing anything. It only reads, and prints no secret. The steps that need a person or a recording are
# printed at the end. Run: scripts/test/suite_live.sh INSTALL_DIR
set -euo pipefail

cd "${1:-.}"
[[ -f .env && -f scripts/common.sh ]] || {
    echo "usage: scripts/test/suite_live.sh INSTALL_DIR (a folder setup has run in)" >&2
    exit 2
}
# shellcheck source=scripts/common.sh
source scripts/common.sh
export_image_tag

failed=0
pass() { echo "ok   $1"; }
miss() {
    echo "FAIL $1"
    failed=$((failed + 1))
}
expect() {
    local what="$1"
    shift
    if "$@" > /dev/null 2>&1; then pass "$what"; else miss "$what"; fi
}

expect "the compose files resolve" docker compose config --quiet

data="$(get_env_value CUTROOM_DATA_DIR)"
logs="$(docker compose logs --no-color 2> /dev/null || true)"
shopt -s nullglob
for file in "$data"/secrets/*; do
    name="${file##*/}"
    if [[ "$(stat -c %a "$file")" == 600 ]]; then pass "$name is private"; else miss "$name has mode $(stat -c %a "$file")"; fi
    # The pattern comes from the file, so the secret is on no command line and nothing of it is printed.
    if grep -qF -f "$file" <<< "$logs"; then miss "$name is in a container's log"; else pass "$name is in no log"; fi
done

if has_overlay docker-compose.engine.yml; then
    published="$(docker compose port ot-engine 8710 2> /dev/null || true)"
    if [[ -z "$published" || "$published" == *:0 ]]; then
        pass "the engine publishes no port"
    else
        miss "the engine publishes $published"
    fi
    state="$(docker compose ps --format '{{.Service}} {{.Health}}' 2> /dev/null | awk '$1 == "ot-engine" { print $2 }')"
    if [[ "$state" == healthy ]]; then pass "the engine is healthy"; else miss "the engine is ${state:-not running}"; fi
fi

echo
echo "What the app finds:"
if ! ./opencutroom.sh health; then
    miss "the app is healthy"
fi

cat << 'END'

By hand, on recordings made for the test (not family footage):
  1. Every ability above is ready, or missing with a reason that is true.
  2. OpenProcessor: search, one video's highlight and face tracks, a thumbnail and one pull. A read key without
     library.read is named as such.
  3. Engine: a two-speaker recording gives words, word times and two speakers; loudness, noise, laughter, clean-up
     and separation where their models are installed.
  4. Two jobs at once and one cancel: the page stays usable, the job is dropped, the shared folder is left empty.
  5. Stop our own engine and give a wrong OpenProcessor address: the editor opens, cuts and exports, each feature
     says why it is off, and it comes back within a minute of the service returning.
END
((failed == 0)) || {
    echo "$failed check(s) failed"
    exit 1
}
