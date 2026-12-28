#!/bin/bash
# Tests docker/entrypoint.sh on a temporary data folder: it makes HOME, TMPDIR and the video folder, keeps the key
# store 0600 (and makes none with a database host), runs the command, and on an unusable data folder explains and waits
# instead of exiting.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
entry="$here/entrypoint.sh"
work="$(mktemp -d)"
trap 'chmod -R u+rwx "$work"; rm -rf "$work"' EXIT
failures=0
unset CUTROOM_DB_HOST

fail() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}

mode() { stat -c %a "$1"; }

run() {
    local data="$1"
    shift
    env CUTROOM_DATA="$data" HOME="$data/home" TMPDIR="$data/tmp" SCARLET_VIDEO_DIR="$data/videos" "$entry" "$@"
}

# 1. A fresh data folder: folders made, store created 0600, command run.
data="$work/fresh"
mkdir -p "$data"
if out="$(run "$data" echo started)"; then
    [[ "$out" == "started" ]] || fail "the command did not run: $out"
else
    fail "the entrypoint failed on a fresh data folder"
fi
for dir in home tmp videos; do
    [[ -d "$data/$dir" ]] || fail "$dir was not made"
done
[[ -f "$data/cutroom.sqlite" ]] || fail "the store was not created"
[[ "$(mode "$data/cutroom.sqlite")" == "600" ]] || fail "a new store is $(mode "$data/cutroom.sqlite"), not 600"
[[ "$(mode "$data/home")" == "700" ]] || fail "HOME is $(mode "$data/home"), not 700"

# 2. An older store and its WAL files at 0644 are tightened; folders outside the data folder are left alone.
data="$work/old"
mkdir -p "$data"
for file in cutroom.sqlite cutroom.sqlite-wal cutroom.sqlite-shm; do
    printf 'x' > "$data/$file"
    chmod 644 "$data/$file"
done
env CUTROOM_DATA="$data" HOME="$work/elsewhere" TMPDIR= SCARLET_VIDEO_DIR= "$entry" true \
    || fail "the entrypoint failed on an older store"
for file in cutroom.sqlite cutroom.sqlite-wal cutroom.sqlite-shm; do
    [[ "$(mode "$data/$file")" == "600" ]] || fail "$file stayed $(mode "$data/$file")"
done
[[ ! -e "$work/elsewhere" ]] || fail "a HOME outside the data folder was made"

# A one-off command (the data move) on a bad data folder fails at once: it must not wait as the server does.
status=0
timeout 5 env CUTROOM_DATA="$work/nowhere" HOME= TMPDIR= SCARLET_VIDEO_DIR= "$entry" cutroom database move \
    2> /dev/null || status=$?
[[ "$status" == 1 ]] || fail "a one-off command on a missing data folder ended with $status, not 1"

# 3. With a database host the store is in PostgreSQL: no SQLite file is made, and one that is there stays private.
data="$work/postgres"
mkdir -p "$data"
CUTROOM_DB_HOST=postgres run "$data" true || fail "the entrypoint failed with a database host"
[[ ! -e "$data/cutroom.sqlite" ]] || fail "a store file was made although a database host is set"
printf 'x' > "$data/cutroom.sqlite"
chmod 644 "$data/cutroom.sqlite"
CUTROOM_DB_HOST=postgres run "$data" true || fail "the entrypoint failed with a database host and an unmoved store"
[[ "$(mode "$data/cutroom.sqlite")" == "600" ]] || fail "an unmoved store stayed $(mode "$data/cutroom.sqlite")"
# Empty, or only spaces, means SQLite to cutroom, so the private file is made.
for host in "" "  "; do
    rm -f "$data/cutroom.sqlite"
    CUTROOM_DB_HOST="$host" run "$data" true || fail "the entrypoint failed with the host [$host]"
    [[ -f "$data/cutroom.sqlite" && "$(mode "$data/cutroom.sqlite")" == "600" ]] \
        || fail "no private store was made with the host [$host]"
done

# 4. An unusable data folder: a clear message, and the entrypoint waits rather than exits (no restart loop).
data="$work/readonly"
mkdir -p "$data"
chmod 500 "$data"
if [[ $(id -u) -ne 0 ]]; then
    status=0
    timeout 2 env CUTROOM_DATA="$data" "$entry" true 2> "$work/err" || status=$?
    [[ $status -eq 124 ]] || fail "an unwritable data folder ended with $status instead of waiting"
    grep -q "cannot write the data folder" "$work/err" || fail "no clear message: $(cat "$work/err")"
    grep -q "install -d -o" "$work/err" || fail "the message does not say how to fix it"
    # Not a plain docker compose: that asks for an image tag that is not published (opencutroom.sh exports VERSION).
    grep -q "opencutroom.sh restart" "$work/err" || fail "the message does not say how to start again: $(cat "$work/err")"
fi
status=0
timeout 2 env CUTROOM_DATA="$work/missing" "$entry" true 2> "$work/err" || status=$?
[[ $status -eq 124 ]] || fail "a missing data folder ended with $status instead of waiting"
grep -q "does not exist" "$work/err" || fail "no clear message for a missing folder: $(cat "$work/err")"

if [[ $failures -gt 0 ]]; then
    echo "entrypoint_test: $failures failure(s)" >&2
    exit 1
fi
echo "entrypoint_test: ok"
