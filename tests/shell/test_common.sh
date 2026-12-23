#!/bin/bash
# scripts/common.sh: reading and writing .env one line at a time, and the generated password.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
# shellcheck source=scripts/common.sh
source "$ROOT/scripts/common.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
env_file="$tmp/.env"

cat > "$env_file" << 'ENV'
# CUTROOM_BIND_ADDR=0.0.0.0
PLAIN=value
SPACED = spaced value # a comment
QUOTED="has # hash"
SINGLE='it\'s'
TWICE=first
TWICE=second
ENV
check "a plain value" value "$(get_env_value PLAIN "$env_file")"
check "spaces and a trailing comment are dropped" "spaced value" "$(get_env_value SPACED "$env_file")"
check "a hash inside quotes stays" "has # hash" "$(get_env_value QUOTED "$env_file")"
check "an escaped single quote" "it's" "$(get_env_value SINGLE "$env_file")"
check "the last line wins" second "$(get_env_value TWICE "$env_file")"
check "a commented line is not a value" "" "$(get_env_value CUTROOM_BIND_ADDR "$env_file")"
check "a missing file is empty" "" "$(get_env_value PLAIN "$tmp/none")"

set_env_value PLAIN 'new\value&' "$env_file"
check "a value is written literally" 'new\value&' "$(get_env_value PLAIN "$env_file")"
set_env_value ADDED yes "$env_file"
check "a new key is appended" yes "$(get_env_value ADDED "$env_file")"
check "each key once" 1 "$(grep -c '^PLAIN=' "$env_file")"
check "the file stays private" 600 "$(stat -c %a "$env_file")"
status=0
(set_env_value BAD $'two\nlines' "$env_file") 2> /dev/null || status=$?
check "a value over two lines is refused" 1 "$status"

one="$(generate_password)"
two="$(generate_password)"
check "a password is 48 hex characters" yes "$([[ "$one" =~ ^[0-9a-f]{48}$ ]] && echo yes)"
check "and new each time" yes "$([[ "$one" != "$two" ]] && echo yes)"

check "the default instance name" opencutroom "$(cd "$tmp" && COMPOSE_PROJECT_NAME="" project_name)"
finish
