#!/usr/bin/env bash
# Compares the copied engine contract with the commit in engine.pin, read from a checkout of OpenTranscribe:
# $OPENTRANSCRIBE_SRC, or transcribe-app beside this repository's main checkout. The Rust tests check the copies against
# the pin's checksums; this shows that the pin itself is true.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
main="$(dirname "$(git -C "$here" rev-parse --path-format=absolute --git-common-dir)")"
src="${OPENTRANSCRIBE_SRC:-$main/../transcribe-app}"
commit="$(sed -n 's/^commit=//p' "$here/engine.pin")"
if ! git -C "$src" cat-file -e "$commit^{commit}" 2> /dev/null; then
    echo "no commit $commit in $src; set OPENTRANSCRIBE_SRC to a checkout that has it" >&2
    exit 2
fi
status=0
while read -r _ file; do
    if ! git -C "$src" show "$commit:engine/proto/$file" | cmp -s - "$here/$file"; then
        echo "differs from OpenTranscribe at $commit: $file"
        status=1
    fi
done < <(grep -E '^[0-9a-f]{64}  ' "$here/engine.pin")
exit $status
