#!/bin/bash
# Container start, before `cutroom serve`: check that the data folder is usable, make the folders that HOME, TMPDIR and
# SCARLET_VIDEO_DIR point to under it, and keep the key store (cutroom.sqlite, without a database host) private to this
# user.
set -euo pipefail

data="${CUTROOM_DATA:-/data}"

# A missing or read-only data folder is a setup mistake: say what to run on the host, then wait instead of exiting,
# so `restart: unless-stopped` does not loop. The health check reports the container as unhealthy meanwhile.
# A one-off command (`cutroom database move`) fails at once instead: nothing would end the wait.
command="${2:-}"
refuse() {
    echo "opencutroom: $1" >&2
    echo "opencutroom: on the host run: install -d -o $(id -u) -g $(id -g) -m 700 \"\$CUTROOM_DATA_DIR\"" >&2
    echo "opencutroom: then: ./opencutroom.sh restart" >&2
    [[ "$command" != database ]] || exit 1
    exec sleep infinity
}

[[ -d "$data" ]] || refuse "the data folder $data does not exist"
[[ -w "$data" && -x "$data" ]] \
    || refuse "user $(id -u) cannot write the data folder $data (owner $(stat -c %u:%g "$data"), mode $(stat -c %a "$data"))"

for dir in "${HOME:-}" "${TMPDIR:-}" "${SCARLET_VIDEO_DIR:-}"; do
    if [[ -n "$dir" && "$dir" == "$data"/* ]]; then
        (umask 077 && mkdir -p "$dir")
    fi
done

# The store holds the suite keys. SQLite gives its -wal and -shm files the database file's mode, so creating the
# file 0600 before cutroom opens it keeps all three private; an older 0644 store is tightened.
# With a database host the store is in PostgreSQL: no file is made, and one that is there (not moved yet) stays private.
db="$data/cutroom.sqlite"
host="${CUTROOM_DB_HOST:-}"
[[ -e "$db" || -n "${host//[[:space:]]/}" ]] || (umask 077 && : > "$db")
for file in "$db" "$db-wal" "$db-shm"; do
    if [[ -e "$file" ]]; then
        chmod 600 "$file"
    fi
done

exec "$@"
