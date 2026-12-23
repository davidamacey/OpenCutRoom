#!/bin/bash
# Vulnerability gate: fail on HIGH and CRITICAL findings, except those in a reasoned allowlist.
#
# usage: trivy_gate.sh [--allowlist FILE] [--severity LIST] [--ignore-unfixed] [image|fs|config] TARGET
#   image  scan a built image (default)         fs  scan a directory (lockfiles)
#   config scan Dockerfiles and compose files; when TARGET is a repository's top folder, not the folders git ignores
#
# Allowlist (default scripts/release/trivy-allowlist.txt): one entry per line,
# `CVE-2025-0001 exp:2025-04-01 # reason` (90 days out by default), with the expiry in Trivy's .trivyignore syntax.
# A line with no reason, no date or a date that has passed is rejected (exit 2). As in Trivy, an entry has expired from
# 00:00 UTC on its date. Blank lines and lines that start with # are comments.
# Exit: 0 clean, 1 findings, 2 unusable input (a gate that cannot run must not look green).
set -euo pipefail

allowlist="scripts/release/trivy-allowlist.txt"
severity="${SCAN_SEVERITY:-HIGH,CRITICAL}"
extra=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --allowlist)
            allowlist="$2"; shift 2
            ;;
        --severity)
            severity="$2"; shift 2
            ;;
        --ignore-unfixed)
            extra+=(--ignore-unfixed); shift
            ;;
        *) break ;;
    esac
done
mode="image"
if [[ "${1:-}" =~ ^(image|fs|config)$ ]]; then
    mode="$1"
    shift
fi
target="${1:-}"
[[ -n "$target" ]] || {
    echo "usage: trivy_gate.sh [options] [image|fs|config] TARGET" >&2; exit 2
}
command -v trivy > /dev/null || {
    echo "trivy_gate: trivy is not installed" >&2; exit 2
}

# Checked in bash, not with `date -d`: BSD date has no such option.
is_date() {
    local year=$((10#${1:0:4})) day=$((10#${1:8:2})) last=0
    case "${1:5:2}" in
        01 | 03 | 05 | 07 | 08 | 10 | 12) last=31 ;;
        04 | 06 | 09 | 11) last=30 ;;
        02)
            last=28
            if ((year % 4 == 0 && (year % 100 != 0 || year % 400 == 0))); then last=29; fi
            ;;
    esac
    ((day >= 1 && day <= last))
}

entry='^[[:space:]]*([A-Za-z0-9_.:/-]+)[[:space:]]+exp:([0-9]{4}-[0-9]{2}-[0-9]{2})[[:space:]]+#[[:space:]]*[^[:space:]]'
today="$(date -u +%F)"
ignorefile="$(mktemp)"
trap 'rm -f "$ignorefile"' EXIT
if [[ -f "$allowlist" ]]; then
    lineno=0
    while IFS= read -r line || [[ -n "$line" ]]; do
        lineno=$((lineno + 1))
        [[ -z "${line//[[:space:]]/}" || "$line" =~ ^[[:space:]]*# ]] && continue
        where="trivy_gate: $allowlist:$lineno:"
        if [[ ! "$line" =~ $entry ]]; then
            echo "$where expected 'ID exp:YYYY-MM-DD # reason', with a reason and an expiry: $line" >&2
            exit 2
        fi
        id="${BASH_REMATCH[1]}"
        expires="${BASH_REMATCH[2]}"
        if ! is_date "$expires"; then
            echo "$where $expires is not a date" >&2
            exit 2
        fi
        if [[ ! "$expires" > "$today" ]]; then
            echo "$where $id expired on $expires: check for a fix, then remove the line or review it again" >&2
            exit 2
        fi
        echo "$id exp:$expires" >> "$ignorefile"
    done < "$allowlist"
fi

args=(--severity "$severity" --exit-code 1 --ignorefile "$ignorefile")
# `trivy config` rejects --no-progress and --scanners (0.76) and would print its usage instead of scanning.
[[ "$mode" == "config" ]] || args+=(--no-progress --scanners vuln)

# git in TARGET, whatever repository a caller's GIT_* variables name.
in_target() {
    (
        while read -r var; do unset "$var"; done < <(git rev-parse --local-env-vars)
        git -C "$target" "$@"
    )
}

# `trivy config` reads every file under TARGET. What git ignores there (build output, caches, lane worktrees) is not
# ours to fix, and a file that vanishes mid-scan stops it. Anything but a repository's top folder is scanned whole.
if [[ "$mode" == "config" ]] && prefix="$(in_target rev-parse --show-prefix 2> /dev/null)" && [[ -z "$prefix" ]]; then
    while IFS= read -r -d '' path; do
        if [[ "$path" == */ ]]; then
            args+=(--skip-dirs "${path%/}")
        fi
    done < <(in_target ls-files -z --others --ignored --exclude-standard --directory)
fi
exec trivy "$mode" "${args[@]}" "${extra[@]}" "$target"
