#!/bin/bash
# Step V of a release (docs/design/05_release_plan.md §3): write the new number into every file that states it and move
# CHANGELOG.md's [Unreleased] entries under it. It commits and tags nothing.
#
# usage: scripts/release/bump_version.sh X.Y.Z
#
# Only the version lines are edited: no lock file is resolved again. `npm version` is not used because it rewrites the
# whole of package.json, and `cargo update` needs every dependency already downloaded.
# Every file is edited in a staging folder first, so a file that cannot be edited leaves the tree as it was.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."
# shellcheck source=scripts/common.sh
source scripts/common.sh

REPOSITORY_URL=https://github.com/davidamacey/OpenCutRoom
URL_PATTERN='raw\.githubusercontent\.com/davidamacey/OpenCutRoom/v[0-9]+\.[0-9]+\.[0-9]+/'
DESKTOP=apps/desktop/src-tauri

[[ $# -eq 1 && "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "usage: scripts/release/bump_version.sh X.Y.Z"
new="$1"
[[ "$new" != "$(< VERSION)" ]] || die "VERSION is $new already"
! grep -qF "## [$new]" CHANGELOG.md || die "CHANGELOG.md already has a section for $new"
awk '$0 == "## [Unreleased]" { inside = 1; next }
    /^## \[|^\[[^]]*\]: / { inside = 0 }
    inside && NF && !/^#/ { found = 1 }
    END { exit !found }' CHANGELOG.md || die "CHANGELOG.md has no entry under [Unreleased]: nothing to release"

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
edited=()

# edit FILE LINES PROGRAM [VAR=VALUE...]: run the awk PROGRAM over FILE into the staging folder. The program counts in
# `done` the lines it replaced, which must be LINES.
edit() {
    local file="$1" lines="$2" program="$3" setting assign=(-v "new=$new")
    shift 3
    for setting in "$@"; do
        assign+=(-v "$setting")
    done
    mkdir -p "$stage/$(dirname "$file")"
    awk "${assign[@]}" -v "want=$lines" "$program"' { print } END { exit done != want }' "$file" > "$stage/$file" \
        || die "$file: expected $lines version line(s) there; nothing was changed"
    edited+=("$file")
}

# The version line of one TOML table.
toml='/^\[/ { inside = ($0 == table) }
    inside && /^version = "/ { $0 = "version = \"" new "\""; done++ }'
edit Cargo.toml 1 "$toml" "table=[workspace.package]"
edit "$DESKTOP/Cargo.toml" 1 "$toml" "table=[package]"

# The version line below each of the named packages of a Cargo.lock.
lock='/^name = / { pick = index(names, " " substr($3, 2, length($3) - 2) " ") > 0 }
    pick && /^version = / { $0 = "version = \"" new "\""; done++; pick = 0 }'
crates=()
for manifest in crates/*/Cargo.toml; do
    crates+=("$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -n 1)")
done
edit Cargo.lock "${#crates[@]}" "$lock" "names= ${crates[*]} "
mapfile -t crates < <(sed -n 's/^name = "\(cutroom-.*\)"$/\1/p' "$DESKTOP/Cargo.lock")
crates+=(opencutroom-desktop)
edit "$DESKTOP/Cargo.lock" "${#crates[@]}" "$lock" "names= ${crates[*]} "

# package.json's own version; a lock file also repeats it for the root package, packages[""].
npm='/^    "": \{/ { root = 1 }
    /^    \}/ { root = 0 }
    /^  "version": "/ || (root && /^      "version": "/) {
        sub(/"version": "[^"]*"/, "\"version\": \"" new "\""); done++ }'
for package in frontend cutroom-mcp docs-site; do
    edit "$package/package.json" 1 "$npm"
    edit "$package/package-lock.json" 2 "$npm"
done

# The API contract names the crates' version; the server's test compares the committed files with the code.
openapi='/^  "info": \{/ { info = 1 }
    /^  \}/ { info = 0 }
    info && /^    "version": "/ { sub(/"version": "[^"]*"/, "\"version\": \"" new "\""); done++ }'
edit crates/cutroom-server/openapi.json 1 "$openapi"
edit frontend/openapi.json 1 "$openapi"

edit setup-opencutroom.sh 1 '/^OPENCUTROOM_VERSION="/ { $0 = "OPENCUTROOM_VERSION=\"" new "\""; done++ }'

# Every page that shows the one-line installer's address.
mapfile -t pages < <(grep -rlE "$URL_PATTERN" README.md docs-site/docs)
((${#pages[@]} > 0)) || die "no documented installer address in README.md or docs-site/docs"
for page in "${pages[@]}"; do
    edit "$page" "$(grep -cE "$URL_PATTERN" "$page")" \
        '$0 ~ url { gsub(url, "raw.githubusercontent.com/davidamacey/OpenCutRoom/v" new "/"); done++ }' \
        "url=${URL_PATTERN//\\/\\\\}"
done

# The [Unreleased] entries go under the new version. `done` counts the one heading; the links are written either way.
changelog='function links() {
        print "[Unreleased]: " repository "/compare/v" new "...HEAD"
        print "[" new "]: " repository "/releases/tag/v" new
        linked = 1
    }
    $0 == "## [Unreleased]" { print; print ""; $0 = "## [" new "] - " date; done++ }
    /^\[Unreleased\]: / { links(); next }'
# The END block of edit() runs after this one, so a changelog without links gets them here.
changelog+=' END { if (!linked) { print ""; links() } }'
edit CHANGELOG.md 1 "$changelog" "date=$(date +%F)" "repository=$REPOSITORY_URL"

printf '%s\n' "$new" > "$stage/VERSION"
edited+=(VERSION)
# Written through, so each file keeps its mode.
for file in "${edited[@]}"; do
    cat "$stage/$file" > "$file"
done
log_success "Version $new is in ${#edited[@]} files. Next: tests/shell/test_version.sh, then commit 'chore(release): $new'"
