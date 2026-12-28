#!/bin/bash
# scripts/build-push.sh and scripts/release/check_image_contents.sh with a fake docker and a fake trivy: what is built,
# checked and pushed, and what the contents check refuses. The fake `docker run` runs the check's real listing against
# a folder that stands for the image's filesystem. Then the release gates' own rules: what trivy_gate.sh hands trivy, and what the round's preflight accepts.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# A git hook's variables would point the git calls below at this repository.
while read -r var; do unset "$var"; done < <(git rev-parse --local-env-vars)

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export CALLS="$tmp/calls.log" FAKE_ROOT="$tmp/image" TRIVY_ARGS="$tmp/trivy.args" IGNORED="$tmp/trivy.ignore"
project="$tmp/project"
project_copy "$project"
mkdir -p "$project/scripts/release"
cp "$ROOT/scripts/build-push.sh" "$project/scripts/"
cp "$ROOT/scripts/release/check_image_contents.sh" "$ROOT/scripts/release/trivy_gate.sh" \
    "$ROOT/scripts/release/trivy-allowlist.txt" "$project/scripts/release/"
version="$(< "$project/VERSION")"
unset CUTROOM_REPOSITORY SCAN_SEVERITY FAKE_USER RUN_FAIL BUILD_FAIL TRIVY_RC

mkdir -p "$tmp/bin"
cat > "$tmp/bin/docker" << 'FAKE'
#!/bin/bash
# The listing of `docker run` spans lines: only its first words go to the log.
if [[ $1 == run ]]; then echo "docker run" >> "$CALLS"; else echo "docker $*" >> "$CALLS"; fi
case "$1 ${2:-}" in
    "image inspect") printf '%s\n' "${FAKE_USER-1000}" ;;
    "build "*) [[ -z "${BUILD_FAIL:-}" ]] || exit 1 ;;
    "run "*)
        [[ -z "${RUN_FAIL:-}" ]] || exit 125
        script="${!#}"
        root_line=$'\ncd /\n' here_line=$'\ncd "$FAKE_ROOT"\n'
        [[ "$script" == *"$root_line"* ]] || exit 125
        sh -c "${script/"$root_line"/"$here_line"}"
        ;;
esac
FAKE
cat > "$tmp/bin/trivy" << 'FAKE'
#!/bin/bash
echo "trivy $1 ${!#}" >> "$CALLS"
printf '%s\n' "$@" > "$TRIVY_ARGS"
while (($#)); do
    [[ $1 != --ignorefile ]] || cp "$2" "$IGNORED"
    shift
done
exit "${TRIVY_RC:-0}"
FAKE
chmod +x "$tmp/bin/docker" "$tmp/bin/trivy"
export PATH="$tmp/bin:$PATH"

# A clean image: what runs, the licences, and the places the check leaves alone.
mkdir -p "$FAKE_ROOT"/app/{licenses,static,engine/node_modules/pkg/{tests,docs}} "$FAKE_ROOT/usr/share/doc/tool/docs" \
    "$FAKE_ROOT/opt/whisper"
touch "$FAKE_ROOT"/app/licenses/{LICENSE,NOTICE,go.txt} "$FAKE_ROOT/app/static/index.html" "$FAKE_ROOT/app/.env.example" \
    "$FAKE_ROOT"/app/engine/node_modules/pkg/{.env,vitest.config.ts,x.test.ts} "$FAKE_ROOT/opt/whisper/whisper-cli"

# run_in SCRIPT [VAR=VALUE...] -- [ARGS...]: sets $status, $output and $calls.
run_in() {
    local script="$1" vars=()
    shift
    while [[ "$1" != -- ]]; do
        vars+=("$1")
        shift
    done
    shift
    : > "$CALLS"
    status=0
    output="$(env "${vars[@]}" bash "$project/$script" "$@" 2>&1 < /dev/null)" || status=$?
    calls="$(grep -vE '^docker (info|compose version( --short)?)$' "$CALLS" || true)"
}
push() { run_in scripts/build-push.sh "$@"; }
contents() { run_in scripts/release/check_image_contents.sh "$@"; }
pushed() { grep '^docker push ' <<< "$calls" || true; }

image=davidamacey/opencutroom
build="docker build --target runtime --build-arg CLAUDE_CODE_VERSION= --tag $image:$version --tag $image:latest ."

push -- --no-push
check "--no-push succeeds" 0 "$status"
check "it builds the runtime stage with both tags" "$build" "$(head -n1 <<< "$calls")"
check_contains "scans the image it built" "trivy image $image:$version" "$calls"
check_contains "and looks inside it" "docker run" "$calls"
check "--no-push never pushes" "" "$(pushed)"

push --
check "a push succeeds" 0 "$status"
check "both tags are pushed" $'docker push '"$image:$version"$'\ndocker push '"$image:latest" "$(pushed)"
check "after the contents check and the scan" \
    "docker build docker image docker run trivy image docker push docker push" \
    "$(awk '{ print $1, $2 }' <<< "$calls" | paste -sd' ' -)"

push TRIVY_RC=1 --
check "a failing scan fails" 1 "$status"
check "and nothing is pushed" "" "$(pushed)"
push BUILD_FAIL=1 --
check "a failing build fails" 1 "$status"
check "and nothing is scanned or pushed" "$build" "$calls"
mkdir "$FAKE_ROOT/app/tests"
push --
check "forbidden content fails" 1 "$status"
check "and nothing is pushed" "" "$(pushed)"
rmdir "$FAKE_ROOT/app/tests"

push -- --version=9.8.7
check "--version= names both tags" \
    "docker build --target runtime --build-arg CLAUDE_CODE_VERSION= --tag $image:9.8.7 --tag $image:latest ." "$(head -n1 <<< "$calls")"
check "and pushes them" $'docker push '"$image:9.8.7"$'\ndocker push '"$image:latest" "$(pushed)"
push -- --no-latest --version=9.8.7
check "--no-latest names one tag" \
    "docker build --target runtime --build-arg CLAUDE_CODE_VERSION= --tag $image:9.8.7 ." "$(head -n1 <<< "$calls")"
check "and pushes only that" "docker push $image:9.8.7" "$(pushed)"
push CUTROOM_REPOSITORY=someone -- --no-push
check_contains "CUTROOM_REPOSITORY names the repository" "--tag someone/opencutroom:$version" "$calls"
push -- --version=
check "an empty version is refused" 1 "$status"
check "before anything is built" "" "$calls"
push -- --bogus
check "an unknown option is refused" 1 "$status"
check "and builds nothing" "" "$calls"
push -- --help
check "--help succeeds" 0 "$status"
check_contains "and names the options" "--no-push" "$output"
check "without docker" "" "$calls"

contents -- "$image:test"
check "a clean image passes" 0 "$status"
check "and says nothing" "" "$output"

# Each of these alone makes the check fail; a path that ends in / is a folder.
for bad in app/tests/ app/docs/ app/docs-site/ app/.git/ app/.env app/.env.local app/frontend/src/ app/frontend/e2e/ \
    app/cutroom-mcp/src/tools.test.ts app/Dockerfile app/playwright.config.ts app/engine/vitest.config.ts; do
    path="${bad%/}"
    top="$path"
    while [[ ! -e "$FAKE_ROOT/$(dirname "$top")" ]]; do top="$(dirname "$top")"; done
    if [[ "$bad" == */ ]]; then
        mkdir -p "$FAKE_ROOT/$path"
    else
        mkdir -p "$(dirname "$FAKE_ROOT/$path")"
        touch "$FAKE_ROOT/$path"
    fi
    contents -- "$image:test"
    check "$bad is refused" 1 "$status"
    check_contains "$bad is named" "holds /$path" "$output"
    rm -rf "${FAKE_ROOT:?}/$top"
done
# Claude Code is never published (its licence): a `claude` on the image's PATH, or its npm package anywhere, also
# inside node_modules, fails the check.
for bad in usr/local/bin/claude usr/local/lib/node_modules/@anthropic-ai/claude-code/ \
    app/engine/node_modules/@anthropic-ai/claude-code-linux-x64/; do
    path="${bad%/}"
    if [[ "$bad" == */ ]]; then
        mkdir -p "$FAKE_ROOT/$path"
    else
        mkdir -p "$(dirname "$FAKE_ROOT/$path")"
        touch "$FAKE_ROOT/$path"
    fi
    contents -- "$image:test"
    check "$bad is refused" 1 "$status"
    check_contains "$bad is named as Claude Code" "holds Claude Code: /$path" "$output"
    rm -rf "${FAKE_ROOT:?}/$path"
done
ln -s ../lib/node_modules/@anthropic-ai/claude-code/bin/claude.exe "$FAKE_ROOT/usr/local/bin/claude"
contents -- "$image:test"
check "a dangling claude link on PATH is refused too" 1 "$status"
rm "$FAKE_ROOT/usr/local/bin/claude"
contents -- "$image:test"
check "and the image without it passes again" 0 "$status"
for file in LICENSE NOTICE go.txt; do
    mv "$FAKE_ROOT/app/licenses/$file" "$tmp/$file"
    contents -- "$image:test"
    check "a missing $file fails" 1 "$status"
    check_contains "and is named" "lacks /app/licenses/$file" "$output"
    mv "$tmp/$file" "$FAKE_ROOT/app/licenses/$file"
done
mv "$FAKE_ROOT/opt/whisper/whisper-cli" "$tmp/whisper-cli"
contents -- "$image:test"
check "an image with no transcriber fails" 1 "$status"
check_contains "and is named" "lacks /opt/whisper/whisper-cli" "$output"
mv "$tmp/whisper-cli" "$FAKE_ROOT/opt/whisper/whisper-cli"
for user in "" root 0 0:0; do
    contents FAKE_USER="$user" -- "$image:test"
    check "USER [$user] is refused" 1 "$status"
done
contents RUN_FAIL=1 -- "$image:test"
check "an image that cannot be inspected is not clean" 2 "$status"
contents --
check "no image is a usage error" 2 "$status"

# The config scan reads every file under its target. What git ignores there (build output, caches, lane worktrees) is
# skipped; every file of ours is still scanned.
tree="$tmp/tree"
mkdir -p "$tree"/{engine/.home/go,.claude/worktrees/x,new,kept/build} "$tmp/plain/build"
git -C "$tree" init -q
printf 'engine/.home/\nbuild/\n' > "$tree/.gitignore"
echo '.claude/' >> "$tree/.git/info/exclude"
touch "$tree"/{Dockerfile,engine/prepare.sh,engine/.home/go/Dockerfile,.claude/worktrees/x/Dockerfile} \
    "$tree"/{new/Dockerfile,kept/build/Dockerfile} "$tmp/plain/build/Dockerfile"
git -C "$tree" add -f engine/prepare.sh kept/build/Dockerfile
: > "$tmp/allow"

gate() { run_in scripts/release/trivy_gate.sh "$@"; }
skipped() { awk 'last == "--skip-dirs" { print } { last = $0 }' "$TRIVY_ARGS" | LC_ALL=C sort | paste -sd' ' -; }

gate -- --allowlist "$tmp/allow" config "$tree"
check "a config scan passes" 0 "$status"
check "and skips only the ignored folders: not new ones, nor a tracked file's" ".claude engine/.home" "$(skipped)"
gate GIT_DIR="$tmp/nowhere" -- --allowlist "$tmp/allow" config "$tree"
check "a caller's git variables change nothing" ".claude engine/.home" "$(skipped)"
gate -- --allowlist "$tmp/allow" config "$tree/engine"
check "a folder below the top is scanned whole" "" "$(skipped)"
check_contains "and is the one scanned" "trivy config $tree/engine" "$calls"
gate -- --allowlist "$tmp/allow" config "$tmp/plain"
check "a folder outside git is scanned whole" "0 " "$status $(skipped)"
gate -- --allowlist "$tmp/allow" fs "$tree"
check "a lockfile scan skips nothing" "" "$(skipped)"

# The allowlist: every entry has an expiry and a reason, and trivy gets the expiry in its own .trivyignore form.
allow() {
    printf '%s\n' "$@" > "$tmp/allow"
    : > "$IGNORED"
    gate -- --allowlist "$tmp/allow" image x:1
}
allow '# a comment' '' 'CVE-2025-0001 exp:2999-01-01 # no fix yet' 'CVE-2025-0002 exp:2996-02-29 # leap day'
check "entries with an expiry and a reason are accepted" 0 "$status"
check "and handed to trivy with their expiry" \
    $'CVE-2025-0001 exp:2999-01-01\nCVE-2025-0002 exp:2996-02-29' "$(cat "$IGNORED")"
for bad in 'CVE-2025-0001 # no date' 'CVE-2025-0001 exp:2999-01-01' 'CVE-2025-0001 exp:2000-01-01 # past' \
    "CVE-2025-0001 exp:$(date -u +%F) # today" 'CVE-2025-0001 exp:2999-02-29 # no such day' \
    'CVE-2025-0001 exp:2999-13-01 # no such month'; do
    allow "$bad"
    check "[$bad] is refused before any scan" "2 " "$status $calls"
done

# The round's preflight: engine/.scarlet must be what engine/prepare.sh would make of this tree's pin and patches. The
# real prepare.sh writes the stamp, from a stand-in Scarlet; the other tools and the free disk are stand-ins too.
quiet_git() { git -c user.name=test -c user.email=test@example.invalid "$@" > /dev/null; }
commit_all() {
    quiet_git -C "$1" add -A
    quiet_git -C "$1" update-ref HEAD "$(git -c user.name=test -c user.email=test@example.invalid -C "$1" \
        commit-tree "$(git -C "$1" write-tree)" -m init)"
}
upstream="$tmp/scarlet" round="$tmp/round"
mkdir -p "$upstream" "$round"/{scripts/test,engine/patches,.venv/bin} "$tmp/tools"
quiet_git -C "$upstream" init -q
echo one > "$upstream/a.txt"
commit_all "$upstream"
quiet_git -C "$upstream" tag -a v1 -m v1
printf 'tag=v1\ncommit=%s\n' "$(git -C "$upstream" rev-parse 'v1^{commit}')" > "$round/engine/scarlet.pin"
printf -- '--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-one\n+two\n' > "$round/engine/patches/0001-two.patch"
cp "$ROOT/scripts/test/round.sh" "$round/scripts/test/"
cp "$ROOT/engine/prepare.sh" "$round/engine/"
cp "$ROOT/VERSION" "$round/"
for tool in .venv/bin/pre-commit ../tools/{npm,curl,cargo,gh}; do printf '#!/bin/bash\n' > "$round/$tool"; done
printf '#!/bin/bash\nprintf "Avail\\n500G\\n"\n' > "$tmp/tools/df"
chmod +x "$round/.venv/bin/pre-commit" "$tmp/tools"/*
quiet_git -C "$round" init -q
commit_all "$round"

prepare() { SCARLET_REPO="$upstream" bash "$round/engine/prepare.sh" --fetch > /dev/null; }
preflight() {
    status=0
    output="$(PATH="$tmp/tools:$PATH" bash "$round/scripts/test/round.sh" --preflight 2>&1)" || status=$?
}
stale() {
    preflight
    check "$1 fails the preflight" 2 "$status"
    check_contains "which says to prepare the engine" "run engine/prepare.sh" "$output"
}

stale "a tree with no engine source"
prepare
preflight
check "the engine source of this tree passes the preflight" 0 "$status"
check_contains "and it says so" "preflight ok" "$output"
printf -- '--- /dev/null\n+++ b/b.txt\n@@ -0,0 +1 @@\n+new\n' > "$round/engine/patches/0002-b.patch"
stale "a patch added since"
prepare
preflight
check "preparing again passes it" 0 "$status"
sed -i.bak 's/^+new$/+newer/' "$round/engine/patches/0002-b.patch"
stale "a patch changed since"
prepare
sed -i.bak 's/^commit=.*/commit=0000000000000000000000000000000000000000/' "$round/engine/scarlet.pin"
stale "a pin moved since"
# A round on a computer with a live instance, whose .env runs :VERSION: the round leaves :VERSION and :latest where they
# were, and its stack and fresh install run the image tagged with the commit. The fake docker keeps the tags as files.
mkdir -p "$round"/{scripts/release,.claude} "$tmp/tags" "$tmp/live"
cp "$ROOT/scripts/build-push.sh" "$ROOT/scripts/common.sh" "$round/scripts/"
cp "$ROOT/opencutroom.sh" "$ROOT/docker-compose.yml" "$ROOT/docker-compose.postgres.yml" "$round/"
cp "$ROOT/scripts/engine-models.sh" "$ROOT/scripts/database.sh" "$round/scripts/"
# opencutroom.sh wants a .env; the round sets every setting the stack needs itself.
: > "$round/.env"
printf '#!/bin/bash\n' > "$round/scripts/release/check_image_contents.sh"
printf '#!/bin/bash\necho "$*" >> "%s"\n' "$tmp/trivy.calls" > "$round/scripts/release/trivy_gate.sh"
printf '#!/bin/bash\necho "${FRESH_IMAGE_TAG:-unset}" > "%s"\n' "$tmp/fresh.tag" > "$round/scripts/test/fresh_install.sh"
printf '#!/bin/bash\n' > "$tmp/tools/trivy"
cat > "$tmp/tools/docker" << 'FAKE'
#!/bin/bash
# tag_file NAME: the file that holds NAME's image id.
tag_file() { echo "$TAGS/${1##*/}"; }
case "$1 $2" in
    "build "*)
        while (($# > 0)); do
            [[ "$1" != --tag ]] || echo round > "$(tag_file "$2")"
            shift
        done
        ;;
    "tag "*) cp "$(tag_file "$2")" "$(tag_file "$3")" ;;
    "image inspect") cat "$(tag_file "${*: -1}")" 2> /dev/null ;;
    "compose up")
        IFS=: read -r -a files <<< "$COMPOSE_FILE"
        cat "${files[@]:1}" < /dev/null > "$TAGS/../stack.overlay"
        ;;
    "compose ps") echo "app running healthy" ;;
esac
FAKE
chmod +x "$round"/scripts/release/*.sh "$round/scripts/test/fresh_install.sh" "$tmp/tools"/{docker,trivy}
printf 'tag=v1\ncommit=%s\n' "$(git -C "$upstream" rev-parse 'v1^{commit}')" > "$round/engine/scarlet.pin"
prepare
commit_all "$round"
live="opencutroom:$(< "$round/VERSION")"
echo live > "$tmp/tags/$live"
echo live > "$tmp/tags/opencutroom:latest"
status=0
output="$(env -u COMPOSE_FILE -u COMPOSE_PROJECT_NAME PATH="$tmp/tools:$PATH" TAGS="$tmp/tags" \
    bash "$round/scripts/test/round.sh" --only images,stack,fresh --out "$tmp/live" 2>&1 < /dev/null)" || status=$?
round_tag="$(< "$round/VERSION")-g$(git -C "$round" rev-parse HEAD | cut -c1-12)"
check "the round passes" 0 "$status"
check_contains "the database image is scanned, by the digest it is pinned to" "image postgres:18.7-trixie@sha256:" \
    "$(cat "$tmp/trivy.calls" 2> /dev/null)"
check "and leaves :VERSION as it was" live "$(< "$tmp/tags/$live")"
check "and :latest" live "$(< "$tmp/tags/opencutroom:latest")"
check_contains "the stack runs the round's image" "image: davidamacey/opencutroom:$round_tag" \
    "$(cat "$tmp/stack.overlay" 2> /dev/null)"
check_contains "without background preparation" 'SCARLET_BACKGROUND_PREP: "0"' \
    "$(cat "$tmp/stack.overlay" 2> /dev/null)"
check "and so does the fresh install" "$round_tag" "$(cat "$tmp/fresh.tag" 2> /dev/null)"
finish
