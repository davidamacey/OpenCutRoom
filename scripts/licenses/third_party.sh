#!/bin/bash
# Third-party licence files for the image and the desktop packages, made at build time, and the check that every
# dependency's licence may ship in an AGPL-3.0-or-later program. The allowed licences are deny.toml's [licenses] allow
# list, the one list cargo-deny, cargo-about and the npm check all read.
#
#   third_party.sh allowed                                 print the allowed licences, one per line
#   third_party.sh rust <Cargo.toml> <out> [--features <list>] [<target>...]
#                                                          the crates compiled into a program (cargo-about), built with
#                                                          those cargo features: a crate only a feature adds needs them
#   third_party.sh npm <project dir> <out> [<list>]        a package's production npm tree (license-checker-rseidelsohn),
#                                                          or only the name@version lines of <list> (the page's bundle)
#   third_party.sh node <node program> <out>               Node.js's own LICENSE for that program's version
#   third_party.sh index <licences dir>                    index.json: the files there and where the source is, for
#                                                          the About section (OPENCUTROOM_SOURCE_URL, AGPL-3.0 §13)
#   third_party.sh desktop <licences dir> <target> <node>  everything the desktop package ships, then the index
#                                                          (build_desktop.sh and, through Git Bash, build_desktop.ps1)
#
# Needs cargo-about 0.9.3 on PATH for `rust` (cargo install cargo-about --version 0.9.3 --locked --features cli; `desktop` installs
# it under CARGO_TARGET_DIR when missing) and npx for `npm`.
# Docs: https://embarkstudios.github.io/cargo-about/ and https://github.com/RSeidelsohn/license-checker-rseidelsohn
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
deny="${DENY_TOML:-$here/../../deny.toml}"
checker="license-checker-rseidelsohn@5.0.1"
about_version="0.9.3"
# Where the Corresponding Source of this build is offered. A changed copy run for others must name its own.
source_url="${OPENCUTROOM_SOURCE_URL:-https://github.com/davidamacey/OpenCutRoom}"

die() {
    echo "third_party: $*" >&2
    exit 1
}

allowed() {
    [[ -f $deny ]] || die "no deny.toml at $deny"
    local list
    list="$(sed -n '/^\[licenses\]/,/^\[/{/^allow = \[/,/^\]/p;}' "$deny" | grep -o '"[^"]*"' | tr -d '"')"
    [[ -n $list ]] || die "no [licenses] allow list in $deny"
    echo "$list"
}

rust() {
    local manifest="$1" out="$2"
    shift 2
    local -a features=()
    if [[ "${1:-}" == --features ]]; then
        [[ -n "${2:-}" ]] || die "--features needs a list"
        features=(--features "$2")
        shift 2
    fi
    command -v cargo-about > /dev/null 2>&1 || die "cargo-about is not installed"
    [[ "$(cargo-about --version)" == "cargo-about $about_version" ]] || die "need cargo-about $about_version"
    local config status=0
    config="$(mktemp)"
    {
        echo "accepted = ["
        allowed | sed 's/.*/    "&",/'
        echo "]"
        echo "ignore-build-dependencies = true"
        echo "ignore-dev-dependencies = true"
        echo "private = { ignore = true }"
        if (($# > 0)); then
            printf 'targets = ['
            printf '"%s", ' "$@"
            echo "]"
        fi
    } > "$config"
    mkdir -p "$(dirname "$out")"
    # --fail: a crate whose licence cannot be read or is not accepted stops the build.
    # The expansion that is also safe for an empty array in the bash 3.2 of macOS (the desktop build).
    cargo-about generate --locked --fail --manifest-path "$manifest" ${features[@]+"${features[@]}"} -c "$config" \
        -o "$out" "$here/about.hbs" || status=$?
    rm -f "$config"
    return "$status"
}

npm_tree() {
    local dir="$1" out="$2" list="${3:-}"
    [[ -f $dir/package.json ]] || die "no package.json in $dir"
    local -a scope=(--start "$dir" --excludePrivatePackages)
    local wanted=""
    if [[ -n $list ]]; then
        [[ -s $list ]] || die "empty package list: $list"
        wanted="$(sort -u "$list")"
        scope+=(--includePackages "$(paste -sd ';' - <<< "$wanted")")
    else
        scope+=(--production)
    fi
    local run=(npx --yes "$checker")
    # The tool's own SPDX matching (spdx-satisfies): what is left after excluding the allowed licences is refused,
    # and so is a package with no licence it can read.
    local refused
    refused="$("${run[@]}" "${scope[@]}" --excludeLicenses "$(allowed | paste -sd , -)" --json)"
    if [[ "$(tr -d '[:space:]' <<< "$refused")" != "{}" ]]; then
        echo "$refused" >&2
        die "npm packages in $dir under a licence deny.toml does not allow (above)"
    fi
    local found
    found="$("${run[@]}" "${scope[@]}" --json)"
    if [[ -n $wanted ]]; then
        # Every bundled package must be in the tree the tool reads, or its notice would be silently missing.
        local missing
        missing="$(comm -23 <(echo "$wanted") <(node -e 'for (const k of Object.keys(JSON.parse(require("fs").readFileSync(0, "utf8")))) console.log(k)' <<< "$found" | sort -u))"
        [[ -z $missing ]] || die "bundled but not found under $dir: $missing"
    fi
    mkdir -p "$(dirname "$out")"
    "${run[@]}" "${scope[@]}" --plainVertical --out "$out"
    [[ -s $out ]] || die "nothing written to $out"
}

node_licence() {
    local program="$1" out="$2" version text=""
    version="$("$program" --version)"
    [[ $version == v* ]] || die "not a Node program: $program"
    local candidate
    for candidate in "$(dirname "$program")/LICENSE" "$(dirname "$program")/../LICENSE" \
        "$(dirname "$program")/../share/doc/node/LICENSE"; do
        if [[ -f $candidate && "$(head -n 1 "$candidate")" == "Node.js is licensed"* ]]; then
            text="$(cat "$candidate")"
            break
        fi
    done
    if [[ -z $text ]]; then
        # Official images and version managers keep only the program; the licence is the one at its release tag.
        text="$(curl -fsSL --retry 3 --max-time 60 "https://raw.githubusercontent.com/nodejs/node/$version/LICENSE")"
        [[ "$(head -n 1 <<< "$text")" == "Node.js is licensed"* ]] || die "unexpected Node LICENSE for $version"
    fi
    mkdir -p "$(dirname "$out")"
    printf 'Node.js %s\nSource: https://github.com/nodejs/node/tree/%s\n\n%s\n' "$version" "$version" "$text" > "$out"
}

index() {
    local dir="$1"
    [[ -d $dir ]] || die "no folder $dir"
    [[ $source_url == https://* ]] || die "OPENCUTROOM_SOURCE_URL must be an https address: $source_url"
    (cd "$dir" && find . -type f ! -name index.json | sed 's|^\./||' | LC_ALL=C sort) \
        | SOURCE_URL="$source_url" node -e 'const files = require("fs").readFileSync(0, "utf8").split("\n").filter(Boolean);
            const source = process.env.SOURCE_URL;
            process.stdout.write(JSON.stringify({ source, files }, null, 1) + "\n");' > "$dir/index.json"
}

# The desktop package: the programs it carries and the code built into them.
desktop() {
    local out="$1" target="$2" node="$3"
    local repo scarlet sources
    repo="$(cd "$here/../.." && pwd)"
    scarlet="$repo/engine/.scarlet"
    sources="$scarlet/apps/desktop/scripts/runtime-notice-sources"
    if [[ "$(cargo-about --version 2> /dev/null)" != "cargo-about $about_version" ]]; then
        local root="${CARGO_TARGET_DIR:-$repo/.claude/tmp/cargo-target/desktop}/cargo-about"
        cargo install cargo-about --version "$about_version" --locked --features cli --root "$root"
        PATH="$root/bin:$PATH"
    fi
    mkdir -p "$out/scarlet-runtime"
    cp "$repo/LICENSE" "$repo/NOTICE" "$out/"
    cp "$scarlet/LICENSE" "$out/scarlet.txt"
    rust "$repo/Cargo.toml" "$out/rust-crates-cutroom.txt" "$target"
    rust "$repo/apps/desktop/src-tauri/Cargo.toml" "$out/rust-crates-desktop.txt" "$target"
    npm_tree "$repo/frontend" "$out/npm-page.txt" "$repo/frontend/.svelte-kit/bundled-packages.txt"
    npm_tree "$repo/cutroom-mcp" "$out/npm-cutroom-mcp.txt"
    local package
    for package in apps/server apps/agent packages/mcp; do
        npm_tree "$scarlet/$package" "$out/npm-engine-${package##*/}.txt"
    done
    node_licence "$node" "$out/node.txt"
    # Chrome for Testing carries the credits of Chromium and every library it links.
    cp "$scarlet/apps/desktop/src-tauri/binaries/chrome-headless-shell/LICENSE.headless_shell" \
        "$out/chrome-headless-shell.txt"
    # Scarlet's notices for whisper.cpp and ggml, the speech and filler runtimes, ONNX Runtime and the models, and
    # the libraries built into whisper.cpp and sherpa-onnx (its collect-public-notices.mjs ships the same files).
    cp -R "$scarlet/apps/desktop/src-tauri/licenses/." "$out/scarlet-runtime/"
    cp "$sources/whisper-audio-dependencies.txt" "$sources/sherpa-dependencies.txt" "$sources/rnnoise-models.txt" \
        "$sources/onnxruntime-1.28.2-third-party.txt" "$out/scarlet-runtime/"
    case "$target" in
        *-apple-darwin | *-windows-msvc)
            mkdir -p "$out/ffmpeg"
            cp "$here/ffmpeg.txt" "$here/GPL-3.0.txt" "$out/ffmpeg/"
            ;;
    esac
    # The NSIS installer, Tauri's NSIS helper and the Windows GPU runtimes.
    [[ $target != *-windows-msvc ]] || cp -R "$sources/../windows-runtime-notices" "$out/windows-runtime"
    index "$out"
}

command="${1:-}"
shift || true
case "$command" in
    allowed) allowed ;;
    rust) (($# >= 2)) || die "usage: rust <Cargo.toml> <out> [--features <list>] [<target>...]" && rust "$@" ;;
    npm) (($# == 2 || $# == 3)) || die "usage: npm <project dir> <out> [<list>]" && npm_tree "$@" ;;
    node) (($# == 2)) || die "usage: node <node program> <out>" && node_licence "$@" ;;
    index) (($# == 1)) || die "usage: index <licences dir>" && index "$@" ;;
    desktop) (($# == 3)) || die "usage: desktop <licences dir> <target> <node program>" && desktop "$@" ;;
    *) die "usage: third_party.sh allowed | rust | npm | node | index | desktop (see the header)" ;;
esac
