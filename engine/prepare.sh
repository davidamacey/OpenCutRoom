#!/usr/bin/env bash
# Build Scarlet's engine, assistant host and MCP packages at the pinned tag into engine/.scarlet (git-ignored).
# The frontend and cutroom-mcp link to the built packages there; the desktop app takes its engine from there too.
#   engine/prepare.sh              source from $SCARLET_REPO (a local clone) if set, else the tag's GitHub archive
#   engine/prepare.sh --sea        also build the single-file engine (desktop sidecar) with Scarlet's build-sea.mjs
#   engine/prepare.sh --fetch      only fetch the pinned source (enough for npm install of the file: links)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tree="$here/.scarlet"
tag="$(sed -n 's/^tag=//p' "$here/scarlet.pin")"
commit="$(sed -n 's/^commit=//p' "$here/scarlet.pin")"
sea=0
fetch_only=0
[[ "${1:-}" == "--sea" ]] && sea=1
[[ "${1:-}" == "--fetch" ]] && fetch_only=1

fetch() {
    rm -rf "$tree" && mkdir -p "$tree"
    if [[ -n "${SCARLET_REPO:-}" ]]; then
        local found
        found="$(git -C "$SCARLET_REPO" rev-parse "$tag^{commit}")"
        [[ "$found" == "$commit" ]] || {
            echo "tag $tag is $found in $SCARLET_REPO, pinned $commit" >&2; exit 1
        }
        git -C "$SCARLET_REPO" archive --format=tar "$tag" | tar -x -C "$tree"
    else
        curl -fsSL --max-time 300 "https://github.com/Forward-Future/scarlet/archive/$commit.tar.gz" \
            | tar -xz -C "$tree" --strip-components=1
    fi
    local patch
    for patch in "$here"/patches/*.patch; do
        [[ -e "$patch" ]] || continue
        # A patch that does not apply whole stops the build: none is ever half applied.
        (cd "$tree" && git apply -p1 --check "$patch") || {
            echo "patch does not apply: $patch" >&2; exit 1
        }
        (cd "$tree" && git apply -p1 "$patch")
    done
    echo "$stamp" > "$tree/.pinned"
}

# The stamp names the tag, the commit and every patch's content, so adding or changing a patch rebuilds the tree.
stamp="$tag $commit $(cat "$here"/patches/*.patch 2> /dev/null | sha256sum | cut -c1-16)"
if [[ ! -f "$tree/.pinned" || "$(cat "$tree/.pinned")" != "$stamp" ]]; then
    fetch
fi
[[ $fetch_only == 1 ]] && {
    echo "Scarlet $tag source in $tree"; exit 0
}

docker build -q -t opencutroom-engine-builder -f "$here/builder.Dockerfile" "$here" > /dev/null
build='pnpm install --frozen-lockfile --store-dir "$STORE" && pnpm --filter "@scarlet/server..." --filter "@scarlet/agent..." --filter "@scarlet/mcp..." build'
[[ $sea == 1 ]] && build="$build && node apps/server/scripts/build-sea.mjs --out build/scarlet-engine"
mkdir -p "$here/.pnpm-store" "$here/.home"
# Same absolute path inside and out, so pnpm's links work from the host; files stay owned by this user.
docker run --rm --cpus "${PREPARE_CPUS:-8}" --user "$(id -u):$(id -g)" -e HOME="$here/.home" -e STORE="$here/.pnpm-store" \
    -v "$here:$here" -w "$tree" opencutroom-engine-builder bash -c "$build"
echo "Scarlet $tag built in $tree"
