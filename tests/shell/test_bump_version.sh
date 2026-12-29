#!/bin/bash
# scripts/release/bump_version.sh on a scratch copy of the files that state the release number: test_version.sh and
# test_setup.sh pass after it, one of them fails when any one file it wrote is put back, and only version lines change.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
old="$(< "$ROOT/VERSION")"
new=9.8.7
repository=https://github.com/davidamacey/OpenCutRoom
desktop=apps/desktop/src-tauri

# What the script writes and what the two version tests read.
cd "$ROOT"
for path in VERSION Cargo.toml Cargo.lock crates/*/Cargo.toml "$desktop"/Cargo.{toml,lock} \
    {frontend,cutroom-mcp,docs-site}/package{,-lock}.json {crates/cutroom-server,frontend}/openapi.json \
    README.md docs-site/docs setup-opencutroom.sh opencutroom.sh .env.example docker-compose*.yml docker/seccomp.json \
    crates/cutroom-core/src/config.rs scripts/{common,suite,engine-models,database}.sh scripts/release/bump_version.sh tests/shell/{lib,test_setup,test_version}.sh; do
    [[ -e "$path" ]] || continue
    mkdir -p "$tmp/before/$(dirname "$path")"
    cp -R "$path" "$tmp/before/$path"
done
# Its own changelog: the real one has nothing under [Unreleased] right after a release.
cat > "$tmp/before/CHANGELOG.md" << 'END'
# Changelog

## [Unreleased]

### Added

- First thing.
END
cp -R "$tmp/before" "$tmp/after"

# bump VERSION [FOLDER]: sets $status and $output.
bump() {
    status=0
    output="$(bash "${2:-$tmp/after}/scripts/release/bump_version.sh" "$1" 2>&1)" || status=$?
}

# untouched WHAT: the copy still equals the original.
untouched() {
    check "$1 changes nothing" "" "$(diff -rq "$tmp/before" "$tmp/after" 2>&1 || true)"
}

# refused WHAT VERSION
refused() {
    bump "$2"
    check "$1 is refused" 1 "$status"
    untouched "$1"
}

refused "a version that is not x.y.z" 9.8
refused "no version" ""
refused "the present version" "$old"
cp "$tmp/after/CHANGELOG.md" "$tmp/changelog"
printf '# Changelog\n\n## [Unreleased]\n\n### Added\n' > "$tmp/after/CHANGELOG.md"
bump "$new"
check "an empty [Unreleased] is refused" 1 "$status"
check_contains "and says why" "[Unreleased]" "$output"
cp "$tmp/changelog" "$tmp/after/CHANGELOG.md"
untouched "an empty [Unreleased]"
# The last file it edits lacks its line: nothing before it may have been written.
sed -i 's/"version"/"release"/' "$tmp/after/frontend/openapi.json"
bump "$new"
check "a file without its version line is refused" 1 "$status"
check_contains "by name" frontend/openapi.json "$output"
cp "$tmp/before/frontend/openapi.json" "$tmp/after/frontend/openapi.json"
untouched "a file without its version line"

bump "$new"
check "the bump succeeds" 0 "$status"
[[ "$status" == 0 ]] || echo "$output"

written=(VERSION Cargo.toml Cargo.lock "$desktop/Cargo.toml" "$desktop/Cargo.lock"
    {frontend,cutroom-mcp,docs-site}/package{,-lock}.json {crates/cutroom-server,frontend}/openapi.json
    setup-opencutroom.sh README.md docs-site/docs/installation/install.md
    docs-site/docs/getting-started/quick-start.md docs-site/docs/operations/update.md)
changed="$(cd "$tmp/after" && find . -type f -printf '%P\n' | while read -r path; do
    cmp -s "$path" "$tmp/before/$path" || echo "$path"
done | sort)"
check "it writes every file that states the version, and no other" \
    "$(printf '%s\n' "${written[@]}" CHANGELOG.md | sort)" "$changed"
others=""
for path in "${written[@]}"; do
    others+="$({ diff "$tmp/before/$path" "$tmp/after/$path" || true; } \
        | awk -v old="$old" -v new="$new" -v path="$path" \
            '/^</ && !index($0, old) || /^>/ && !index($0, new) { print path ": " $0 }')"
done
check "only version lines change: no lock file is regenerated" "" "$others"
check "the setup script stays executable" yes "$([[ -x "$tmp/after/setup-opencutroom.sh" ]] && echo yes)"

today="$(date +%F)"
check "[Unreleased] becomes the release's dated section, with its links" "# Changelog

## [Unreleased]

## [$new] - $today

### Added

- First thing.

[Unreleased]: $repository/compare/v$new...HEAD
[$new]: $repository/releases/tag/v$new" "$(< "$tmp/after/CHANGELOG.md")"

# The version tests: green on the bumped copy, red with any one file left at the old number. test_setup.sh takes
# seconds, so its runs go side by side.
declare -A wants=(["setup-opencutroom.sh"]="FAIL the installer's version is VERSION"
    ["README.md"]="FAIL the documented installer URLs name the tag")
for path in docs-site/docs/{installation/install,getting-started/quick-start,operations/update}.md; do
    wants[$path]="${wants["README.md"]}"
done
status=0
output="$(bash "$tmp/after/tests/shell/test_version.sh" 2>&1)" || status=$?
check "test_version.sh passes after the bump" "0 " "$status $(grep '^FAIL' <<< "$output" || true)"

# skipped PATH: a copy of the bumped tree with PATH left as it was; prints its folder.
skipped() {
    local folder="$tmp/skip/${1//\//_}"
    mkdir -p "$tmp/skip"
    cp -R "$tmp/after" "$folder"
    cp "$tmp/before/$1" "$folder/$1"
    echo "$folder"
}

for path in "${written[@]}"; do
    [[ -z "${wants[$path]:-}" ]] || continue
    folder="$(skipped "$path")"
    status=0
    output="$(bash "$folder/tests/shell/test_version.sh" 2>&1)" || status=$?
    check "test_version.sh fails when $path is skipped" 1 "$status"
    [[ "$path" == VERSION ]] || check_contains "naming $path" "FAIL $path" "$output"
done

declare -A runs
for path in "${!wants[@]}"; do
    folder="$(skipped "$path")"
    bash "$folder/tests/shell/test_setup.sh" > "$folder.log" 2>&1 &
    runs[$path]=$!
done
status=0
output="$(bash "$tmp/after/tests/shell/test_setup.sh" 2>&1)" || status=$?
check "test_setup.sh passes after the bump" "0 " "$status $(grep '^FAIL' <<< "$output" || true)"
for path in "${!wants[@]}"; do
    status=0
    wait "${runs[$path]}" || status=$?
    check "test_setup.sh fails when $path is skipped" 1 "$status"
    check_contains "for $path" "${wants[$path]}" "$(cat "$tmp/skip/${path//\//_}.log")"
done

# The release after it: the link for [Unreleased] is there now and is replaced.
sed -i 's/^## \[Unreleased\]$/## [Unreleased]\n\n### Fixed\n\n- Second thing./' "$tmp/after/CHANGELOG.md"
bump 9.9.0
check "the next bump succeeds" 0 "$status"
check "with the newer release above and one [Unreleased] link" "# Changelog

## [Unreleased]

## [9.9.0] - $today

### Fixed

- Second thing.

## [$new] - $today

### Added

- First thing.

[Unreleased]: $repository/compare/v9.9.0...HEAD
[9.9.0]: $repository/releases/tag/v9.9.0
[$new]: $repository/releases/tag/v$new" "$(< "$tmp/after/CHANGELOG.md")"
refused_again="$(cat "$tmp/after/VERSION")"
bump "$new"
check "a version the changelog already has is refused" "1 $refused_again" "$status $(cat "$tmp/after/VERSION")"
finish
