#!/usr/bin/env bash
# Every file copied from Scarlet starts with "// Copied from Scarlet (MIT ...), <path> at <tag>." and must still match
# that path in engine/.scarlet byte for byte after the header line, unless it is listed in engine/copies_changed.txt.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tree="$root/engine/.scarlet"
status=0
while IFS= read -r file; do
    src="$(sed -n '1s/.*), \(.*\) at v[0-9.]*\.$/\1/p' "$file")"
    [[ -n "$src" ]] || continue
    if grep -qxF "${file#"$root/"}" "$root/engine/copies_changed.txt" 2> /dev/null; then continue; fi
    if ! diff -q <(tail -n +2 "$file") "$tree/$src" > /dev/null; then
        echo "differs from Scarlet: ${file#"$root/"} ($src)"
        status=1
    fi
done < <(rg -l --glob '*.ts' --glob '*.svelte' '^// Copied from Scarlet \(MIT' "$root/frontend/src" "$root/cutroom-mcp" 2> /dev/null)
exit $status
