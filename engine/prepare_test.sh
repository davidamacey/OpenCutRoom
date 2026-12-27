#!/usr/bin/env bash
# Tests engine/prepare.sh --fetch against a small local "Scarlet" repo, with the engine folder inside another git
# work tree as it is in OpenCutRoom: a patch changes the tree, a patch that does not apply whole stops the script,
# and a changed patch fetches the tree again. No network, no Docker.
set -euo pipefail

# Run from a git hook, git's variables would point the test's git calls at OpenCutRoom's own repo and index.
while read -r var; do unset "$var"; done < <(git rev-parse --local-env-vars)

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failures=0

fail() {
    echo "FAIL: $*" >&2
    failures=$((failures + 1))
}

quiet_git() {
    git -c user.name=test -c user.email=test@example.invalid "$@" > /dev/null
}

# The upstream: one file, tagged. Plumbing (commit-tree), so no commit hook of this machine runs in the fixture.
upstream="$work/upstream"
mkdir -p "$upstream"
quiet_git -C "$upstream" init -q
printf 'one\n' > "$upstream/a.txt"
quiet_git -C "$upstream" add a.txt
commit="$(git -c user.name=test -c user.email=test@example.invalid -C "$upstream" commit-tree \
    "$(git -C "$upstream" write-tree)" -m init)"
quiet_git -C "$upstream" tag -a v1 -m v1 "$commit"

# The parent repo with engine/ inside it, like OpenCutRoom.
repo="$work/repo"
mkdir -p "$repo/engine/patches"
quiet_git -C "$repo" init -q
cp "$here/prepare.sh" "$repo/engine/prepare.sh"
printf 'tag=v1\ncommit=%s\n' "$commit" > "$repo/engine/scarlet.pin"
printf '.scarlet/\n' > "$repo/engine/.gitignore"

patch_to() {
    cat > "$repo/engine/patches/0001-change.patch" << END
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-one
+$1
END
}

run_fetch() {
    SCARLET_REPO="$upstream" "$repo/engine/prepare.sh" --fetch > "$work/out" 2>&1
}

# 1. A patch changes the fetched tree.
patch_to two
if run_fetch; then
    [[ "$(cat "$repo/engine/.scarlet/a.txt")" == "two" ]] || fail "the patch was not applied: $(cat "$repo/engine/.scarlet/a.txt")"
else
    fail "prepare.sh --fetch failed: $(cat "$work/out")"
fi

# 2. A changed patch fetches the tree again and applies the new one.
patch_to three
if run_fetch; then
    [[ "$(cat "$repo/engine/.scarlet/a.txt")" == "three" ]] || fail "a changed patch did not refetch: $(cat "$repo/engine/.scarlet/a.txt")"
else
    fail "prepare.sh --fetch failed after a patch change: $(cat "$work/out")"
fi

# 3. An unchanged pin and patches keep the tree as it is.
printf 'local edit\n' > "$repo/engine/.scarlet/marker"
run_fetch || fail "prepare.sh --fetch failed on an unchanged pin: $(cat "$work/out")"
[[ -f "$repo/engine/.scarlet/marker" ]] || fail "an unchanged pin fetched the tree again"

# 4. A patch that does not apply stops the script and leaves no stamp.
cat > "$repo/engine/patches/0002-broken.patch" << 'END'
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-not in the file
+four
END
if run_fetch; then
    fail "a patch that does not apply passed"
else
    grep -q "0002-broken.patch" "$work/out" || fail "the error does not name the patch: $(cat "$work/out")"
    [[ ! -f "$repo/engine/.scarlet/.pinned" ]] || fail "a failed fetch left a stamp, so the next run would skip it"
fi

# 5. The patches apply whatever the repo around engine/ is: here its .git points at a removed worktree.
rm -f "$repo/engine/patches/0002-broken.patch"
rm -rf "$repo/.git"
printf 'gitdir: %s/gone\n' "$work" > "$repo/.git"
patch_to five
if run_fetch; then
    [[ "$(cat "$repo/engine/.scarlet/a.txt")" == "five" ]] || fail "the patch was not applied beside a broken repo"
else
    fail "prepare.sh --fetch depends on the repo around engine/: $(cat "$work/out")"
fi

# 6. An unknown option is refused.
if "$repo/engine/prepare.sh" --nonsense > /dev/null 2>&1; then
    fail "an unknown option was accepted"
fi

# 7. The build container asks for no more CPUs than Docker has, which Docker refuses. A fake docker with 2 records them.
printf '{ "packageManager": "pnpm@1.2.3" }\n' > "$repo/engine/.scarlet/package.json"
mkdir -p "$work/bin"
cat > "$work/bin/docker" << 'END'
#!/bin/bash
case "$1" in
    info) echo "$NCPU" ;;
    run) [[ "$*" =~ --cpus\ ([^ ]+) ]] && echo "${BASH_REMATCH[1]}" > "$CPUS_FILE" ;;
esac
END
chmod +x "$work/bin/docker"
# cpus WANT NCPU [VAR=VALUE...]
cpus() {
    local want="$1" ncpu="$2"
    shift 2
    env SCARLET_REPO="$upstream" PATH="$work/bin:$PATH" NCPU="$ncpu" CPUS_FILE="$work/cpus" "$@" \
        "$repo/engine/prepare.sh" > "$work/out" 2>&1 || fail "prepare.sh failed with $ncpu CPUs: $(cat "$work/out")"
    [[ "$(cat "$work/cpus")" == "$want" ]] || fail "$ncpu CPUs, $*: asked for $(cat "$work/cpus"), not $want"
}
cpus 2 2
cpus 8 64
cpus 3 64 PREPARE_CPUS=3

# 8. The Mac build: older systems have shasum, not sha256sum, and bash 3.2, which has no ${var@Q}.
if grep -qF '@Q}' <<< "$(grep -v '^[[:space:]]*#' "$repo/engine/prepare.sh")"; then
    fail "prepare.sh uses \${var@Q}, which bash 3.2 does not have"
fi
mkdir -p "$work/mac"
for tool in bash git sed cat dirname rm mkdir tar cut id; do
    ln -s "$(command -v "$tool")" "$work/mac/$tool"
done
cat > "$work/mac/shasum" << END
#!$(command -v bash)
[[ "\$*" == "-a 256" ]] || exit 9
exec $(command -v sha256sum)
END
chmod +x "$work/mac/shasum"
rm -rf "$repo/engine/.scarlet"
if SCARLET_REPO="$upstream" PATH="$work/mac" "$repo/engine/prepare.sh" --fetch > "$work/out" 2>&1; then
    [[ "$(cat "$repo/engine/.scarlet/.pinned")" == "v1 $commit $(cat "$repo"/engine/patches/*.patch | sha256sum | cut -c1-16)" ]] \
        || fail "shasum gave another stamp: $(cat "$repo/engine/.scarlet/.pinned")"
else
    fail "prepare.sh --fetch needs sha256sum: $(cat "$work/out")"
fi

# 9. The build script carries the package filters to the builder as they are.
printf '{ "packageManager": "pnpm@1.2.3" }\n' > "$repo/engine/.scarlet/package.json"
cat > "$work/bin/docker" << 'END'
#!/bin/bash
case "$1" in
    info) echo 4 ;;
    run) printf '%s' "${@: -1}" | head -n 1 > "$CPUS_FILE" ;;
esac
END
env SCARLET_REPO="$upstream" PATH="$work/bin:$PATH" CPUS_FILE="$work/line" "$repo/engine/prepare.sh" \
    > "$work/out" 2>&1 || fail "prepare.sh failed: $(cat "$work/out")"
packages="$(bash -c "$(sed 's/); .*/)/' "$work/line"); printf '%s|' \"\${PACKAGES[@]}\"")"
[[ "$packages" == "--filter|@scarlet/server...|--filter|@scarlet/agent...|--filter|@scarlet/mcp...|" ]] \
    || fail "the builder got other package filters: $packages"

if [[ $failures -gt 0 ]]; then
    echo "prepare_test: $failures failure(s)" >&2
    exit 1
fi
echo "prepare_test: ok"
