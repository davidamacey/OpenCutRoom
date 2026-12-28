#!/bin/bash
# The tests that need a PostgreSQL server: the store's and the tool keys' behaviour, query plans on filled tables,
# migrations and the instance lock. It starts a throwaway server on a free loopback port with its data in memory, runs
# them and removes it. They sit behind the Cargo feature `postgres-tests`, so a plain `cargo test` leaves them out.
#
# Status: pending its first wave run.
#
# usage: scripts/test/postgres.sh [TEST_FILTER]   (default: postgres, which is in the path of each of them)
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

# The image an install runs, by digest.
IMAGE="postgres:18.7-trixie@sha256:6ffe8a1f493d046f17c6ba72238347d9b9c63bf90d1dd385ecee394942eaf8bc"
FEATURES="cutroom-server/postgres,cutroom-tools/postgres-tests"
READY_SECONDS=60

for tool in docker cargo; do
    command -v "$tool" > /dev/null || {
        echo "$tool is not installed" >&2
        exit 2
    }
done

name="opencutroom-postgres-test-$$"
cleanup() {
    local status=$?
    [[ "$status" == 0 ]] || docker logs --tail 40 "$name" >&2 2> /dev/null || true
    docker rm --force --volumes "$name" > /dev/null 2>&1 || true
}
trap cleanup EXIT

# Handed over by name, so it is in no process's arguments.
POSTGRES_PASSWORD="$(head -c 24 /dev/urandom | base64 | tr -d '/+=')"
export POSTGRES_PASSWORD
# Each test has a database and two pools of its own. Nothing here has to survive a crash.
docker run --detach --name "$name" --env POSTGRES_PASSWORD --publish 127.0.0.1::5432 \
    --tmpfs /var/lib/postgresql:size=4g --shm-size 256m --memory 6g \
    "$IMAGE" -c max_connections=400 -c fsync=off -c full_page_writes=off > /dev/null

# Over TCP: the server its entrypoint runs first, to set things up, listens on a socket only.
deadline=$((SECONDS + READY_SECONDS))
until docker exec "$name" pg_isready --quiet --host 127.0.0.1 --username postgres; do
    ((SECONDS < deadline)) || {
        echo "PostgreSQL did not start within $READY_SECONDS s" >&2
        exit 1
    }
    sleep 0.5
done

TEST_POSTGRES_PORT="$(docker port "$name" 5432/tcp | sed -n '1s/.*://p')"
export TEST_POSTGRES_PORT TEST_POSTGRES_PASSWORD="$POSTGRES_PASSWORD"

# A filter that matches nothing passes, so the tests are counted first.
tests=(cargo test --locked -p cutroom-core -p cutroom-tools -p cutroom-server --features "$FEATURES" --lib)
listed="$("${tests[@]}" -- --list)"
for suite in store::contract::postgres:: store::postgres:: keys::contract::postgres::; do
    grep -q "^$suite" <<< "$listed" || {
        echo "no test of $suite was built" >&2
        exit 1
    }
done
"${tests[@]}" "${1:-postgres}" -- --test-threads=8
