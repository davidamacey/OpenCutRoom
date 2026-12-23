#!/bin/bash
# scripts/licenses/third_party.sh: the allowlist read from deny.toml, the npm check's verdicts (with a fake npx that
# answers as license-checker-rseidelsohn does) and the index the About section reads. No network.
# The desktop package is also built on macOS, so every check runs with `paste` and `find` that refuse what BSD's refuse.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

script="$ROOT/scripts/licenses/third_party.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# BSD paste needs a file operand (`-` for stdin), and BSD find has no -printf. The rest goes to the real tools.
mkdir -p "$tmp/bsd"
REAL_PASTE="$(command -v paste)" REAL_FIND="$(command -v find)"
export REAL_PASTE REAL_FIND
cat > "$tmp/bsd/paste" << 'FAKE'
#!/bin/bash
args=("$@") operands=0
while (($#)); do
    case "$1" in
        -d | -sd) shift ;;
        -?*) ;;
        *) operands=1 ;;
    esac
    shift
done
((operands)) || { echo "usage: paste [-s] [-d delimiters] file ..." >&2; exit 1; }
exec "$REAL_PASTE" "${args[@]}"
FAKE
cat > "$tmp/bsd/find" << 'FAKE'
#!/bin/bash
for arg; do
    [[ $arg != -printf ]] || { echo "find: -printf: unknown primary or operator" >&2; exit 1; }
done
exec "$REAL_FIND" "$@"
FAKE
chmod +x "$tmp/bsd/paste" "$tmp/bsd/find"
export PATH="$tmp/bsd:$PATH"

allowed="$("$script" allowed)"
check_contains "deny.toml's list: MIT" $'\nMIT\n' $'\n'"$allowed"$'\n'
check_contains "an expression with a space stays whole" "Apache-2.0 WITH LLVM-exception" "$allowed"
check "no GPL is allowed" "" "$(grep -i 'gpl' <<< "$allowed" || true)"
check "no comment text leaks into the list" "" "$(grep -i 'font' <<< "$allowed" || true)"

# A fake npx: the refused-licence query answers $REFUSED, the full listing $FOUND, the text output writes a file.
mkdir -p "$tmp/bin" "$tmp/project"
echo '{"name": "p", "private": true}' > "$tmp/project/package.json"
cat > "$tmp/bin/npx" << 'FAKE'
#!/bin/bash
echo "$*" >> "$NPX_LOG"
case "$*" in
    *--excludeLicenses*) printf '%s\n' "$REFUSED" ;;
    *--plainVertical*) while (($#)); do [[ $1 == --out ]] && { echo "svelte 5.63.0" > "$2"; }; shift; done ;;
    *) printf '%s\n' "$FOUND" ;;
esac
FAKE
chmod +x "$tmp/bin/npx"
export NPX_LOG="$tmp/npx.log" FOUND='{"svelte@5.63.0": {"licenses": "MIT"}}'
run_npm() { PATH="$tmp/bin:$PATH" "$script" npm "$tmp/project" "$tmp/out.txt" "$@" 2>&1; }

export REFUSED='{}'
out="$(run_npm && echo passed)"
check_contains "an allowed tree passes" passed "$out"
check "and its notices are written" "svelte 5.63.0" "$(cat "$tmp/out.txt")"
check_contains "the production tree by default" "--production" "$(head -n 1 "$NPX_LOG")"
check_contains "the allowlist goes to the tool comma separated" "MIT,MIT-0" "$(head -n 1 "$NPX_LOG")"

export REFUSED='{"left-pad@1.0.0": {"licenses": "GPL-2.0-only"}}'
out="$(run_npm || echo refused)"
check_contains "a GPL-2.0-only package fails the build" refused "$out"
check_contains "and is named" "left-pad@1.0.0" "$out"

printf 'svelte@5.63.0\nzod@4.6.6\n' > "$tmp/bundled.txt"
: > "$NPX_LOG"
export REFUSED='{}'
out="$(run_npm "$tmp/bundled.txt" || echo refused)"
check_contains "a bundled package the tool cannot find fails the build" "bundled but not found" "$out"
check_contains "and is named" "zod@4.6.6" "$out"
check_contains "a bundle list narrows the tool to it" "--includePackages svelte@5.63.0;zod@4.6.6" "$(head -n 1 "$NPX_LOG")"

mkdir -p "$tmp/licenses/ffmpeg"
touch "$tmp/licenses/NOTICE" "$tmp/licenses/LICENSE" "$tmp/licenses/ffmpeg/GPL-3.0.txt"
OPENCUTROOM_SOURCE_URL=https://example.org/fork "$script" index "$tmp/licenses"
check "the index names the source and every file, sorted" \
    '{"source":"https://example.org/fork","files":["LICENSE","NOTICE","ffmpeg/GPL-3.0.txt"]}' \
    "$(tr -d ' \n' < "$tmp/licenses/index.json")"
out="$(OPENCUTROOM_SOURCE_URL=javascript:alert "$script" index "$tmp/licenses" 2>&1 || echo refused)"
check_contains "a source that is not https is refused" refused "$out"
finish
