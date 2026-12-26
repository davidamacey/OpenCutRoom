#!/bin/bash
# VERSION is the one release number: every manifest and lock file that states it must agree.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

version="$(< "$ROOT/VERSION")"

# toml_version FILE TABLE: the version line of [TABLE].
toml_version() {
    awk -v table="[$2]" '
        $0 == table { inside = 1; next }
        /^\[/ { inside = 0 }
        inside && /^version = / { gsub(/^version = "|"$/, ""); print; exit }
    ' "$ROOT/$1"
}

# locked_version LOCK CRATE: the version a Cargo.lock holds for CRATE.
locked_version() {
    awk -v crate="\"$2\"" '
        /^name = / { name = $3 }
        /^version = / && name == crate { gsub(/"/, "", $3); print $3 }
    ' "$ROOT/$1"
}

check "VERSION is a release number" yes "$([[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] && echo yes)"
check "Cargo.toml [workspace.package]" "$version" "$(toml_version Cargo.toml workspace.package)"
desktop=apps/desktop/src-tauri
check "$desktop/Cargo.toml" "$version" "$(toml_version "$desktop/Cargo.toml" package)"

for package in frontend cutroom-mcp docs-site; do
    check "$package/package.json" "$version" "$(jq -r .version "$ROOT/$package/package.json")"
    check "$package/package-lock.json" "$version" "$(jq -r .version "$ROOT/$package/package-lock.json")"
    check "$package/package-lock.json, its own package" "$version" \
        "$(jq -r '.packages[""].version' "$ROOT/$package/package-lock.json")"
done

# The API contract carries the server crate's version; the server's test compares these files with the code.
for contract in crates/cutroom-server/openapi.json frontend/openapi.json; do
    check "$contract" "$version" "$(jq -r .info.version "$ROOT/$contract")"
done

for manifest in "$ROOT"/crates/*/Cargo.toml; do
    crate="$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -n1)"
    check "Cargo.lock: $crate" "$version" "$(locked_version Cargo.lock "$crate")"
done
# The desktop's own lock: its crate and the workspace crates it builds on.
mapfile -t locked < <(sed -n 's/^name = "\(cutroom-.*\)"$/\1/p' "$ROOT/$desktop/Cargo.lock")
check "the desktop lock lists workspace crates" yes "$( ((${#locked[@]} > 0)) && echo yes)"
for crate in opencutroom-desktop "${locked[@]}"; do
    check "$desktop/Cargo.lock: $crate" "$version" "$(locked_version "$desktop/Cargo.lock" "$crate")"
done

# Releases are out (0.1.0 was the first): a page that says otherwise sends people to a source build or away.
check "no page says that nothing is released" "" "$(cd "$ROOT" \
    && grep -rnsiE 'no release yet|once published|not published yet|(image|packages) (is|are) published yet|not decided yet|until the v[0-9.]+ image' \
        README.md docs-site/README.md docs-site/docs apps/desktop/README.md || true)"
finish
