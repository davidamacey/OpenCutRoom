#!/bin/bash
# Release check of a BUILT image (standards/08, "Runtime image contents"): it holds only what runs. Reading the
# Dockerfile is not enough: a broad COPY can ship tests and docs. Adapted from OpenSpeakers' script of the same name;
# this image is Node and Rust, so what installed npm packages ship (node_modules) is left alone and there is no pip.
#
# usage: check_image_contents.sh IMAGE
# Fails on, anywhere in the image's filesystem outside node_modules:
#   - a tests/, docs/ or docs-site/ folder, except under /usr/share/doc
#   - .git, .env and .env.* (not .env.example), Dockerfile*, playwright*, vitest*, *.test.ts
#   - /app/frontend/src and /app/frontend/e2e
# and on a root USER (empty, root or 0), a missing /app/licenses/LICENSE, NOTICE or go.txt (scarlet-artifacts is Go), or a
# missing /opt/whisper/whisper-cli, without which a new install cannot transcribe.
# Claude Code is never published: its licence may not allow it (owner, 2026-12-23). The check fails on a `claude` in
# any folder of the image's PATH, and on @anthropic-ai/claude-code* anywhere, node_modules included.
# Exit: 0 clean, 1 forbidden or missing content, 2 the image cannot be inspected (never reported as clean).
set -euo pipefail

image="${1:-}"
[[ -n "$image" ]] || {
    echo "usage: check_image_contents.sh IMAGE" >&2
    exit 2
}

cannot_inspect() {
    echo "check_image_contents: cannot inspect $image" >&2
    exit 2
}

user="$(docker image inspect --format '{{.Config.User}}' "$image")" || cannot_inspect

# Runs inside the image. A "@section" line, then one path a line.
listing="$(
    cat << 'SH'
set -eu
cd /
echo @folders
find . -xdev -name node_modules -prune -o -type d \( -name tests -o -name docs -o -name docs-site \) -print
echo @names
find . -xdev -name node_modules -prune -o \( -name .git -o -name .env -o -name '.env.*' -o -name 'Dockerfile*' \
    -o -name 'playwright*' -o -name 'vitest*' -o -name '*.test.ts' \
    -o -path ./app/frontend/src -o -path ./app/frontend/e2e \) -print
echo @claude
IFS=:
for dir in $PATH; do
    if [ -e ".$dir/claude" ] || [ -L ".$dir/claude" ]; then echo ".$dir/claude"; fi
done
unset IFS
find . -xdev -path '*/@anthropic-ai/claude-code*' -prune -print
echo @missing
for file in app/licenses/LICENSE app/licenses/NOTICE app/licenses/go.txt opt/whisper/whisper-cli; do
    [ -f "$file" ] || echo "./$file"
done
SH
)"

# --pull never: a missing image must not be fetched from a registry and checked in its place.
# --user 0: a folder the image's own user cannot read would otherwise go unchecked.
found="$(docker run --rm --pull never --network none --user 0 --entrypoint sh "$image" -c "$listing")" \
    || cannot_inspect

status=0
fail() {
    echo "check_image_contents: $image $1" >&2
    status=1
}

section=""
while IFS= read -r line; do
    path="${line#./}"
    case "$line" in
        @*) section="$line" ;;
        "") ;;
        *)
            case "$section" in
                @folders) [[ "$path" == usr/share/doc/* ]] || fail "holds /$path" ;;
                @names) [[ "${path##*/}" == .env.example ]] || fail "holds /$path" ;;
                @claude) fail "holds Claude Code: /$path" ;;
                @missing) fail "lacks /$path" ;;
            esac
            ;;
    esac
done <<< "$found"

case "${user%%:*}" in
    "" | root | 0) fail "runs as a root USER" ;;
esac
exit "$status"
