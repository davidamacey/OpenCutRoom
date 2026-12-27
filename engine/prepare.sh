#!/usr/bin/env bash
# Build Scarlet's engine, assistant host and MCP packages at the pinned tag, with engine/patches applied, into
# engine/.scarlet (git-ignored). The frontend and cutroom-mcp link to the built packages there; the desktop app takes
# its engine from there; the image build (Dockerfile, stage `engine`) runs this same script.
#   engine/prepare.sh              build in the engine-builder image (the Dockerfile's `engine-builder` stage)
#   engine/prepare.sh --sea        also build the single-file engine (desktop sidecar) with Scarlet's build-sea.mjs
#   engine/prepare.sh --fetch      only fetch and patch the pinned source (enough for npm install of the file: links)
#   engine/prepare.sh --local      build with this machine's Node 24 (the image build and CI, where there is no Docker)
#   engine/prepare.sh --prune      after a build: keep only the production dependencies of the three packages
# Source: $SCARLET_REPO (a local clone) if set, else the pinned commit's GitHub archive.
# The build container uses at most 8 CPUs; PREPARE_CPUS sets another number.
# pnpm is the version Scarlet's package.json names (`packageManager`), run through npx, so it moves with the pin.
set -euo pipefail

# From a git hook, git's own variables (GIT_DIR, GIT_INDEX_FILE...) would point every git call here at that repo.
while read -r var; do unset "$var"; done < <(git rev-parse --local-env-vars)

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(dirname "$here")"
tree="$here/.scarlet"
tag="$(sed -n 's/^tag=//p' "$here/scarlet.pin")"
commit="$(sed -n 's/^commit=//p' "$here/scarlet.pin")"
store="${SCARLET_PNPM_STORE:-$here/.pnpm-store}"
packages=(--filter "@scarlet/server..." --filter "@scarlet/agent..." --filter "@scarlet/mcp...")

mode=docker
sea=0
for arg in "$@"; do
    case "$arg" in
        --sea) sea=1 ;;
        --fetch) mode=fetch ;;
        --local) mode=local ;;
        --prune) mode=prune ;;
        *)
            echo "usage: engine/prepare.sh [--sea] [--fetch | --local | --prune]" >&2
            exit 2
            ;;
    esac
done

apply_patches() {
    # git looks for a repository above the tree (OpenCutRoom's own, a worktree's, or a broken one) and would apply
    # relative to it or refuse. The ceiling stops that search at the tree's parent, so git applies like patch(1).
    local ceiling patch
    ceiling="$(dirname "$(cd "$tree" && pwd -P)")"
    for patch in "$here"/patches/*.patch; do
        [[ -e "$patch" ]] || continue
        # A patch that does not apply whole stops here: none is ever half applied.
        GIT_CEILING_DIRECTORIES="$ceiling" git -C "$tree" apply -p1 --check "$patch" || {
            echo "patch does not apply: $patch" >&2
            exit 1
        }
        GIT_CEILING_DIRECTORIES="$ceiling" git -C "$tree" apply -p1 "$patch"
    done
}

fetch() {
    rm -rf "$tree" && mkdir -p "$tree"
    if [[ -n "${SCARLET_REPO:-}" ]]; then
        local found
        found="$(git -C "$SCARLET_REPO" rev-parse "$tag^{commit}")"
        [[ "$found" == "$commit" ]] || {
            echo "tag $tag is $found in $SCARLET_REPO, pinned $commit" >&2
            exit 1
        }
        git -C "$SCARLET_REPO" archive --format=tar "$tag" | tar -x -C "$tree"
    else
        curl -fsSL --retry 3 --max-time 300 "https://github.com/Forward-Future/scarlet/archive/$commit.tar.gz" \
            | tar -xz -C "$tree" --strip-components=1
    fi
    apply_patches
    echo "$stamp" > "$tree/.pinned"
}

# SHA-256 of stdin. Older macOS has shasum but no sha256sum.
sha256() {
    if command -v sha256sum > /dev/null; then sha256sum; else shasum -a 256; fi
}

# The stamp names the tag, the commit and every patch's content, so adding or changing a patch fetches again.
stamp="$tag $commit $(cat "$here"/patches/*.patch 2> /dev/null | sha256 | cut -c1-16)"

if [[ $mode == prune ]]; then
    [[ -f "$tree/.pinned" && "$(cat "$tree/.pinned")" == "$stamp" ]] || {
        echo "no built Scarlet $tag in $tree to prune" >&2
        exit 1
    }
else
    if [[ ! -f "$tree/.pinned" || "$(cat "$tree/.pinned")" != "$stamp" ]]; then
        fetch
    fi
    if [[ $mode == fetch ]]; then
        echo "Scarlet $tag source in $tree"
        exit 0
    fi
fi

pm="$(sed -n 's/.*"packageManager": *"\([^"+]*\).*/\1/p' "$tree/package.json")"
[[ "$pm" == pnpm@* ]] || {
    echo "no pnpm packageManager in $tree/package.json" >&2
    exit 1
}
# One build, run either here or in the builder container. $PM and $STORE come from the environment.
read -r -d '' build << 'END' || true
pnpm() { npx --yes "$PM" "$@"; }
pnpm install --frozen-lockfile --store-dir "$STORE"
pnpm "${PACKAGES[@]}" build
END
# %q, not ${var@Q}: the Mac's bash 3.2 has no @Q.
build="PACKAGES=($(printf '%q ' "${packages[@]}")); $build"
[[ $sea == 1 ]] && build+=$'\nnode apps/server/scripts/build-sea.mjs --out build/scarlet-engine'

case "$mode" in
    prune)
        # pnpm prune does not work in a workspace; its documented way is to delete node_modules and install --prod.
        rm -rf "$tree/node_modules" "$tree"/apps/*/node_modules "$tree"/packages/*/node_modules
        (cd "$tree" && npx --yes "$pm" install --prod --frozen-lockfile --store-dir "$store" "${packages[@]}")
        echo "Scarlet $tag production dependencies in $tree"
        ;;
    local)
        command -v node > /dev/null || {
            echo "--local needs Node 24 on PATH" >&2
            exit 1
        }
        (cd "$tree" && PM="$pm" STORE="$store" bash -euo pipefail -c "$build")
        echo "Scarlet $tag built in $tree"
        ;;
    docker)
        command -v docker > /dev/null || {
            echo "docker is not installed; use --local with Node 24" >&2
            exit 1
        }
        docker build -q --target engine-builder -t opencutroom-engine-builder -f "$repo/Dockerfile" "$repo" > /dev/null
        mkdir -p "$store" "$here/.home"
        # Docker refuses more CPUs than it has (on a Mac, its virtual machine's).
        cpus="$(docker info --format '{{.NCPU}}')"
        ((cpus <= 8)) || cpus=8
        # Same absolute path inside and out, so pnpm's links work from the host; files stay owned by this user.
        docker run --rm --cpus "${PREPARE_CPUS:-$cpus}" --user "$(id -u):$(id -g)" -e HOME="$here/.home" -e PM="$pm" \
            -e STORE="$store" -v "$here:$here" -v "$store:$store" -w "$tree" opencutroom-engine-builder bash -euo pipefail -c "$build"
        echo "Scarlet $tag built in $tree"
        ;;
esac
