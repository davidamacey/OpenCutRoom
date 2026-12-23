#!/bin/bash
# Builds the desktop app: a deb and an AppImage on Linux (x86_64), a .app and a dmg on macOS. The packages are
# collected in apps/desktop/dist/ with their checksums (SHA256SUMS-<os>-<arch>.txt); nothing is published.
#   scripts/build_desktop.sh                the whole build
#   scripts/build_desktop.sh --stage        only build and stage the bundled files (then `cargo check` or `tauri dev`)
#   scripts/build_desktop.sh --allow-dirty  build although tracked files have uncommitted changes
#
# Windows has its own script, build_desktop.ps1, with the same steps.
#
# Needs: Rust, Node 24 with npm, cmake, unzip, curl; Linux also Docker, ffmpeg and the Tauri system libraries
# (https://v2.tauri.app/start/prerequisites/); macOS also Xcode command line tools and Node 24 from nodejs.org.
#
# macOS signing is ad hoc unless these are set (https://v2.tauri.app/distribute/sign/macos/):
#   APPLE_SIGNING_IDENTITY                     a "Developer ID Application" identity: sign with it
#   APPLE_ID, APPLE_PASSWORD, APPLE_TEAM_ID    and notarise the app and the dmg
# Both are tried before the long build: a throwaway program is signed, and Apple is asked for the notary history.
# Run a signed build from a terminal at the Mac: over SSH the login keychain is locked.
# The Rust build folder is CARGO_TARGET_DIR (default .claude/tmp/cargo-target/desktop); CARGO_BUILD_JOBS defaults to 4.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$repo/apps/desktop/src-tauri"
scarlet="$repo/engine/.scarlet"
scarlet_bin="$scarlet/apps/desktop/src-tauri/binaries"
scarlet_scripts="$scarlet/apps/desktop/scripts"
resources="$app/resources"
sidecars="$app/binaries"
tauri_cli="@tauri-apps/cli@2.13.1"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/.claude/tmp/cargo-target/desktop}"
jobs="${CARGO_BUILD_JOBS:-4}"

die() {
    echo "build_desktop: $*" >&2
    exit 1
}
step() { echo "== $*"; }

stage_only=0
allow_dirty=0
for argument in "$@"; do
    case "$argument" in
        --stage) stage_only=1 ;;
        --allow-dirty) allow_dirty=1 ;;
        *) die "usage: build_desktop.sh [--stage] [--allow-dirty]" ;;
    esac
done

case "$(uname -s)" in
    Linux) platform=linux ;;
    Darwin) platform=macos ;;
    *) die "build on Linux or macOS" ;;
esac

tools=(node npm npx cargo rustc cmake unzip curl)
[[ $platform == linux ]] && tools+=(docker ffmpeg ffprobe sha256sum)
[[ $platform == macos ]] && tools+=(otool xcrun codesign spctl shasum)
for tool in "${tools[@]}"; do
    command -v "$tool" > /dev/null 2>&1 || die "$tool is not installed"
done
triple="$(rustc -vV | sed -n 's/^host: //p')"
[[ $platform == macos || $triple == x86_64-unknown-linux-gnu ]] || die "the Linux package is x86_64 only, not $triple"
version="$(tr -d '[:space:]' < "$repo/VERSION")"
grep -qx "version = \"$version\"" "$app/Cargo.toml" || die "apps/desktop/src-tauri/Cargo.toml is not at VERSION $version"
if [[ $stage_only == 0 && $allow_dirty == 0 && -n $(git -C "$repo" status --porcelain --untracked-files=no) ]]; then
    die "tracked files have uncommitted changes; commit them or pass --allow-dirty"
fi

# macOS: signing is all or nothing. It is tried on a throwaway program, and the notary credentials against Apple,
# before the long build.
signing=0
notarise=0
if [[ $platform == macos ]]; then
    if [[ ${APPLE_SIGNING_IDENTITY:--} == - ]]; then
        # A half-set shell must not sign or notarise part of an ad hoc build.
        unset APPLE_SIGNING_IDENTITY APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID APPLE_CERTIFICATE \
            APPLE_CERTIFICATE_PASSWORD APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_PATH
    else
        signing=1
        preflight="$(mktemp -d)"
        cp /usr/bin/true "$preflight/true"
        if ! codesign --force --timestamp --options runtime --sign "$APPLE_SIGNING_IDENTITY" "$preflight/true"; then
            rm -rf "$preflight"
            die "cannot sign with APPLE_SIGNING_IDENTITY. errSecInternalComponent means the login keychain is locked," \
                "as it is over SSH: build from a terminal at the Mac"
        fi
        rm -rf "$preflight"
        if [[ -n ${APPLE_ID:-} && -n ${APPLE_PASSWORD:-} && -n ${APPLE_TEAM_ID:-} ]]; then
            notarise=1
            xcrun notarytool history --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" \
                > /dev/null || die "cannot reach the notary service with APPLE_ID, APPLE_PASSWORD and APPLE_TEAM_ID"
        fi
    fi
fi

step "Scarlet engine, assistant host and MCP packages"
if [[ $platform == linux ]]; then
    "$repo/engine/prepare.sh" --sea
else
    # The container in prepare.sh makes Linux programs, so the Mac builds natively from the same pinned source.
    node -e 'process.exit(process.versions.node.startsWith("24.") ? 0 : 1)' || die "the engine is built with Node 24"
    if grep -q libnode <<< "$(otool -L "$(command -v node)")"; then
        die "this Node links its own libraries (Homebrew); use the Node 24 build from nodejs.org"
    fi
    "$repo/engine/prepare.sh" --fetch
    (
        cd "$scarlet"
        # The pnpm version Scarlet's lock file is written for.
        pnpm=(npx --yes "$(node -p 'require("./package.json").packageManager.split("+")[0]')")
        "${pnpm[@]}" install --frozen-lockfile
        "${pnpm[@]}" --filter "@scarlet/server..." --filter "@scarlet/agent..." --filter "@scarlet/mcp..." build
        node apps/server/scripts/build-sea.mjs --out build/scarlet-engine
    )
fi
[[ -s $scarlet/build/scarlet-engine ]] || die "the single-file engine was not built"

step "frontend and cutroom-mcp"
[[ -d $repo/frontend/node_modules ]] || (cd "$repo/frontend" && npm ci)
[[ -d $repo/cutroom-mcp/node_modules ]] || (cd "$repo/cutroom-mcp" && npm ci)
(cd "$repo/frontend" && npm run build)

step "stage resources"
rm -rf "$resources" "$sidecars"
mkdir -p "$resources/bin" "$resources/licenses" "$resources/scarlet/samples" "$sidecars"
cp -R "$repo/frontend/build" "$resources/page"
node "$repo/apps/desktop/scripts/bundle-node.mjs" "$resources"
cp -R "$scarlet/skills" "$resources/scarlet/skills"
cp -R "$scarlet/samples/first-project" "$resources/scarlet/samples/first-project"
cp -R "$repo/skills" "$resources/skills"
# The engine looks for these two beside itself (macOS: in ../Resources).
cp -R "$scarlet/build/uhm-runtime" "$scarlet/build/speaker-runtime" "$resources/bin/"

# A program's place: macOS as a Tauri sidecar named for the target, Linux in the resources' bin folder.
place() { # <source> <name>
    local dest="$resources/bin/$2"
    [[ $platform == macos ]] && dest="$sidecars/$2-$triple"
    [[ -s $1 ]] || die "missing or empty: $1"
    cp "$1" "$dest"
    chmod 0755 "$dest"
}

step "engine, Node and the cutroom command"
place "$scarlet/build/scarlet-engine" scarlet-engine
if [[ $platform == linux ]]; then
    # The Node the engine was made from, out of the image prepare.sh built it in.
    docker run --rm --user "$(id -u):$(id -g)" -v "$resources/bin:/out" opencutroom-engine-builder \
        cp /usr/local/bin/node /out/cutroom-node
else
    place "$(command -v node)" cutroom-node
fi
(cd "$repo" && nice -n 19 cargo build --release --locked -p cutroom-server -j "$jobs")
place "$CARGO_TARGET_DIR/release/cutroom" cutroom

step "scarlet-net (the engine writes the assistant's files through it) and the Mac frame renderer"
# Fetches its own pinned Go toolchain.
node "$scarlet_scripts/build-net.mjs"
place "$scarlet_bin/scarlet-net-$triple" scarlet-net
cp "$scarlet_bin/scarlet-net-notices.txt" "$resources/licenses/scarlet-net.txt"
if [[ $platform == macos ]]; then
    arch=arm64
    [[ $triple == x86_64-apple-darwin ]] && arch=x86_64
    node "$scarlet/packages/render/native/mac/build.mjs" "$scarlet/build/scarlet-frames" "$arch"
    place "$scarlet/build/scarlet-frames" scarlet-frames
fi

step "headless browser and ffmpeg (Scarlet's pinned fetch scripts)"
node "$scarlet_scripts/fetch-chrome.mjs"
cp -R "$scarlet_bin/chrome-headless-shell" "$resources/chrome-headless-shell"
# Linux: checks that the distribution's ffmpeg runs (the deb depends on it). macOS: downloads pinned builds.
node "$scarlet_scripts/fetch-ffmpeg.mjs"
if [[ $platform == macos ]]; then
    place "$scarlet_bin/ffmpeg-$triple" ffmpeg
    place "$scarlet_bin/ffprobe-$triple" ffprobe
fi

step "whisper.cpp (transcription when the OpenTranscribe engine is not used)"
nice -n 19 node "$scarlet_scripts/build-whisper.mjs"
place "$scarlet_bin/whisper-cli-$triple" whisper-cli
# Linux only: the optimized CPU build and, when the toolchain was there, the GPU builds the engine tries first.
for variant in whisper-cpu/whisper-cli whisper-vulkan/whisper-cli-x64 whisper-cuda/whisper-cli-x64; do
    [[ $platform == linux && -s $scarlet_bin/$variant ]] || continue
    mkdir -p "$resources/bin/${variant%/*}"
    cp "$scarlet_bin/$variant" "$resources/bin/${variant%/*}/whisper-cli"
done

step "licences: LICENSE, NOTICE and the notices of everything the package carries, checked against deny.toml"
node_program="$resources/bin/cutroom-node"
[[ $platform == macos ]] && node_program="$sidecars/cutroom-node-$triple"
"$repo/scripts/licenses/third_party.sh" desktop "$resources/licenses" "$triple" "$node_program"

for file in page/index.html mcp/dist/index.js scarlet/apps/agent/dist/cli.js chrome-headless-shell/chrome-headless-shell \
    licenses/LICENSE licenses/NOTICE licenses/index.json; do
    [[ -s $resources/$file ]] || die "missing or empty: resources/$file"
done
if [[ $stage_only == 1 ]]; then
    echo "staged in $resources"
    exit 0
fi

# Tauri signs the app and its sidecars. The programs and libraries among the resources are signed here, before the app
# is sealed around them, or notarisation refuses it (Scarlet's .github/scripts/sign-macos-release.sh, v0.1.1538).
sign_resources() {
    local sign=(codesign --force --timestamp --options runtime --sign "$APPLE_SIGNING_IDENTITY")
    local file work
    work="$(mktemp -d)"
    find "$resources/bin/uhm-runtime" "$resources/bin/speaker-runtime" "$resources/chrome-headless-shell" \
        -type f \( -name '*.dylib' -o -name '*.node' \) -print0 > "$work/libraries"
    while IFS= read -r -d '' file; do
        "${sign[@]}" "$file" < /dev/null
    done < "$work/libraries"
    for file in "$resources/mcp/dist/scarlet-artifacts" "$resources/scarlet/apps/agent/dist/scarlet-artifacts"; do
        "${sign[@]}" "$file"
    done
    # Signed away from its folder: codesign takes a program beside a resources/ folder for an old-style bundle.
    cp -p "$resources/chrome-headless-shell/chrome-headless-shell" "$work/"
    "${sign[@]}" --entitlements "$app/ChromeEntitlements.plist" "$work/chrome-headless-shell"
    cp -p "$work/chrome-headless-shell" "$resources/chrome-headless-shell/"
    rm -rf "$work"
}
step "desktop crate tests"
(cd "$repo" && nice -n 19 cargo test --locked --manifest-path "$app/Cargo.toml" -j "$jobs")

config=()
if [[ $signing == 1 ]]; then
    step "sign the programs among the resources"
    sign_resources
    config=(--config "$(node -e 'console.log(JSON.stringify({ bundle: { macOS: { signingIdentity: process.env.APPLE_SIGNING_IDENTITY } } }))')")
fi

# repack_appimage IMAGE WORK: linuxdeploy writes RUNPATH=$ORIGIN into every program it finds, even with NO_STRIP. That
# grows the single-file engine (Node with its code appended) by a page and moves the code it reads from its own end, so
# the engine cannot start. The deb ships the programs untouched; this puts the same files back into the AppImage and
# packs it again with its own runtime and appimagetool from Tauri's linuxdeploy-plugin-appimage.
repack_appimage() {
    local image="$1" work="$2" offset tool name
    tool="$(find "${XDG_CACHE_HOME:-$HOME/.cache}/tauri" -maxdepth 2 -name 'linuxdeploy-plugin-appimage*.AppImage' \
        -type f | head -n 1)"
    [[ -n "$tool" ]] || die "no linuxdeploy-plugin-appimage in Tauri's cache to repack the AppImage with"
    (cd "$work" && "$tool" --appimage-extract > /dev/null && mv squashfs-root plugin)
    (cd "$work" && "$image" --appimage-extract > /dev/null && mv squashfs-root appdir)
    for name in scarlet-engine scarlet-net cutroom-node cutroom; do
        cp -p "$resources/bin/$name" "$work/appdir/usr/lib/OpenCutRoom/bin/$name"
    done
    # Extraction leaves the root folder private; an AppImage is run by other users too (appimagetool checks).
    chmod -R a+rX "$work/appdir"
    offset="$("$image" --appimage-offset)"
    head -c "$offset" "$image" > "$work/runtime"
    ARCH=x86_64 "$work/plugin/usr/bin/appimagetool" --no-appstream --runtime-file "$work/runtime" \
        "$work/appdir" "$image" > /dev/null
    chmod +x "$image"
    rm -rf "${work:?}/plugin" "${work:?}/appdir" "${work:?}/runtime"
}

step "Tauri bundle"
# linuxdeploy's strip and rpath edits can corrupt the single-file engine and Node; NO_STRIP stops the first.
# (macOS ships bash 3.2, where expanding an empty array under `set -u` needs the `+` form.)
(cd "$repo/apps/desktop" && NO_STRIP=1 nice -n 19 npx --yes "$tauri_cli" build ${config[@]+"${config[@]}"} -- --locked -j "$jobs")

bundle="$CARGO_TARGET_DIR/release/bundle"
# target/ keeps older packages: only this version's go into a fresh folder.
dist="$repo/apps/desktop/dist"
rm -rf "$dist"
mkdir -p "$dist"
if [[ $platform == linux ]]; then
    step "check that the AppImage's programs are unchanged"
    images=("$bundle"/appimage/*"$version"*.AppImage)
    debs=("$bundle"/deb/*"$version"*.deb)
    [[ -f ${images[0]} && -f ${debs[0]} ]] || die "no v$version AppImage and deb in $bundle"
    mkdir -p "$repo/.claude/tmp"
    check="$(mktemp -d "$repo/.claude/tmp/appimage.XXXXXX")"
    trap 'rm -rf "$check"' EXIT
    repack_appimage "${images[0]}" "$check"
    (cd "$check" && "${images[0]}" --appimage-extract > /dev/null)
    for name in scarlet-engine scarlet-net cutroom-node cutroom; do
        cmp "$resources/bin/$name" "$check/squashfs-root/usr/lib/OpenCutRoom/bin/$name" \
            || die "bundling changed $name; the AppImage would not run it"
    done
    cp "${images[0]}" "${debs[0]}" "$dist/"
    if command -v objdump > /dev/null 2>&1; then
        floor="$(objdump -T "$CARGO_TARGET_DIR/release/opencutroom" "$resources/bin/cutroom" \
            | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n 1)"
        echo "the packages need $floor or newer"
    fi
else
    dmgs=("$bundle"/dmg/*"$version"*.dmg)
    [[ -f ${dmgs[0]} ]] || die "no v$version dmg in $bundle/dmg"
    program="$bundle/macos/OpenCutRoom.app"
    codesign --verify --deep --strict "$program"
    # Tauri notarises the app itself when these are set; it does not notarise the dmg.
    if [[ $notarise == 1 ]]; then
        step "notarise the dmg and check both"
        xcrun notarytool submit "${dmgs[0]}" --wait \
            --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID"
        xcrun stapler staple "${dmgs[0]}"
        xcrun stapler validate "${dmgs[0]}"
        xcrun stapler validate "$program"
        codesign --verify --deep --strict "${dmgs[0]}"
        spctl -a -vv -t install "${dmgs[0]}"
        spctl --assess --type execute --verbose=2 "$program"
    else
        echo "NOT notarised: a downloaded copy of this dmg is blocked by macOS. For testing only."
    fi
    cp "${dmgs[0]}" "$dist/"
fi
# One list per system and architecture, so the builders' files can sit side by side on a release.
checksum=(sha256sum)
[[ $platform == macos ]] && checksum=(shasum -a 256)
(cd "$dist" && "${checksum[@]}" -- * > "SHA256SUMS-$platform-${triple%%-*}.txt")
ls -lh "$dist"
