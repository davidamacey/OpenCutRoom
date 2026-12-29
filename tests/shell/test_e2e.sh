#!/bin/bash
# What scripts/e2e.sh gives Docker: the stack's settings, and a browser that shares the app container's network, so
# interfaces that come and go on the host cannot fail its requests. docker is a fake, so nothing is started.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

tmp="$(realpath "$(mktemp -d)")"
trap 'rm -rf "$tmp"' EXIT
export DOCKER_LOG="$tmp/docker.log" SEEN="$tmp/seen"

mkdir -p "$tmp/bin" "$SEEN"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
echo "$*" >> "$DOCKER_LOG"
case "$*" in
    "compose "*" up "*)
        cp .claude/tmp/e2e/stack.env .claude/tmp/e2e/override.yml "$SEEN/"
        stat -c %a .claude/tmp/e2e/db_password > "$SEEN/db_password.mode" 2> /dev/null || true
        cp .claude/tmp/e2e/db_password "$SEEN/" 2> /dev/null || true
        ;;
    "run "*)
        printf '%s' "${E2E_PASSWORD:-}" > "$SEEN/password"
        exit "${BROWSER_STATUS:-0}"
        ;;
esac
FAKE
# The script runs only as the container's user, which CI's runner is not.
printf '#!/bin/bash\necho 1000\n' > "$tmp/bin/id"
chmod +x "$tmp/bin/"*

# A checkout as a lane has it: node_modules and the built Scarlet are links into another checkout.
main="$tmp/main" lane="$tmp/lane"
mkdir -p "$main/frontend/node_modules/@playwright/test" "$main/frontend/node_modules/@scarlet" \
    "$main/engine/.scarlet/packages/timeline" "$lane/scripts" "$lane/frontend/e2e"
printf '{\n  "name": "@playwright/test",\n  "version": "9.8.7"\n}\n' \
    > "$main/frontend/node_modules/@playwright/test/package.json"
ln -s ../../../engine/.scarlet/packages/timeline "$main/frontend/node_modules/@scarlet/timeline"
ln -s "$main/frontend/node_modules" "$lane/frontend/node_modules"
cp "$ROOT/scripts/e2e.sh" "$lane/scripts/"
cp -R "$ROOT/frontend/e2e/fixtures" "$ROOT/frontend/e2e/support" "$lane/frontend/e2e/"

# e2e ARGS...: one run; sets $status, $output, $calls and $browser, the `docker run` line.
e2e() {
    : > "$DOCKER_LOG"
    status=0
    output="$(cd "$lane" && env PATH="$tmp/bin:$PATH" E2E_PORT=6003 E2E_IMAGE_VERSION=abc \
        bash scripts/e2e.sh "$@" 2>&1 < /dev/null)" || status=$?
    calls="$(cat "$DOCKER_LOG")"
    browser="$(grep '^run ' "$DOCKER_LOG" || true)"
}

e2e auth.spec.ts --repeat-each 30
check "a passing run" "0" "$status"
[[ "$status" == 0 ]] || echo "$output"
check_contains "the engine prepares nothing nobody asked for" 'SCARLET_BACKGROUND_PREP: "0"' \
    "$(cat "$SEEN/override.yml" 2> /dev/null || true)"
check_contains "and no run downloads a transcriber's models unasked" "SCARLET_BIN_DIR: /nonexistent" \
    "$(cat "$SEEN/override.yml" 2> /dev/null || true)"
check_contains "the browser image is the installed Playwright's" "PLAYWRIGHT_VERSION=9.8.7" \
    "$(grep '^build ' "$DOCKER_LOG" || true)"
check_contains "the browser shares the app's network" "--network container:opencutroom-e2e-app" "$browser"
check_contains "and finds the app on its loopback" "BASE_URL=http://127.0.0.1:5673" "$browser"
check_contains "the tests are read-only" "$lane/frontend:$lane/frontend:ro" "$browser"
check_contains "their report is not" "$lane/frontend/e2e/.artifacts:$lane/frontend/e2e/.artifacts " "$browser"
check_contains "linked packages are where the links point" \
    "$main/frontend/node_modules:$main/frontend/node_modules:ro" "$browser"
check_contains "and so is the built Scarlet" "$main/engine/.scarlet:$main/engine/.scarlet:ro" "$browser"
check_contains "arguments go to playwright test" "playwright test auth.spec.ts --repeat-each 30" "$browser"
# The @alone tests run after all the others, and would bring them all along with a chosen file.
check_contains "chosen tests run one at a time" "--env E2E_WORKERS=1 " "$browser"

password="$(cat "$SEEN/password" 2> /dev/null || true)"
check "the browser gets the stack's password" "CUTROOM_PASSWORD=$password" \
    "$(grep '^CUTROOM_PASSWORD=' "$SEEN/stack.env" 2> /dev/null || true)"
check "and it is on no command line" "no" "$([[ -n "$password" && "$calls" != *"$password"* ]] && echo no || echo yes)"

# New installs get PostgreSQL, so the browser suite runs on it, with a password and a volume of its own.
up="$(grep ' up -d ' <<< "$calls")"
check_contains "the stack is on PostgreSQL" "-f $lane/docker-compose.postgres.yml " "$up"
db_password="$(cat "$SEEN/db_password" 2> /dev/null || true)"
check "with a password of its own, private" "yes 600" \
    "$([[ -n "$db_password" && "$db_password" != "$password" ]] && echo yes) $(cat "$SEEN/db_password.mode")"
check_contains "which the stack reads instead of the checkout's" \
    "db_password:"$'\n'"    file: $lane/.claude/tmp/e2e/db_password" "$(cat "$SEEN/override.yml")"
check "and is on no command line" no "$([[ -n "$db_password" && "$calls" != *"$db_password"* ]] && echo no || echo yes)"
check "a volume left by an earlier run is removed first" 1 \
    "$(grep -n -m1 ' down --remove-orphans --volumes' <<< "$calls" | cut -d: -f1 \
        | awk -v up="$(grep -n -m1 ' up -d ' <<< "$calls" | cut -d: -f1)" '{ print ($1 < up) }')"
check "and this run's is removed after it" 2 "$(grep -c ' down --remove-orphans --volumes' <<< "$calls")"
check "no password file stays" no "$([[ -e "$lane/.claude/tmp/e2e/db_password" ]] && echo yes || echo no)"

E2E_DATABASE=sqlite e2e
check "E2E_DATABASE=sqlite runs it on SQLite" "0 " "$status $(grep -F docker-compose.postgres.yml <<< "$calls" || true)"
check "with no database password" "" "$(grep -F db_password "$SEEN/override.yml" || true)"
E2E_DATABASE=mysql e2e
check "another database is refused" 1 "$status"

E2E_TRANSCRIPT=1 e2e live-transcript
check "the transcript run keeps the built-in transcriber" "" \
    "$(grep SCARLET_BIN_DIR "$SEEN/override.yml" 2> /dev/null || true)"

e2e
check_contains "a whole run goes side by side" "--env E2E_WORKERS=4 " "$browser"
E2E_WORKERS=2 e2e
check_contains "with as many as asked for" "--env E2E_WORKERS=2 " "$browser"

BROWSER_STATUS=3 e2e
check "a failing run fails the script" "3" "$status"
check_contains "and the stack is still removed" "down --remove-orphans" "$calls"

finish
