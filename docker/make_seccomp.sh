#!/bin/bash
# Writes docker/seccomp.json and docker/seccomp-sandbox.json from Docker's default seccomp profile (moby/profiles,
# pinned commit, checked sha256) plus OpenCutRoom's additions. Run it after bumping the pin; commit both outputs.
#   seccomp.json          default + clone, unshare and setns without CAP_SYS_ADMIN: Chrome's namespace sandbox
#                         (captions, graphics) makes a user namespace, as in Playwright's profile.
#   seccomp-sandbox.json  that + mount, umount2 and pivot_root, which bubblewrap (the assistant's shell sandbox)
#                         calls inside its user namespace. The kernel still requires CAP_SYS_ADMIN in that
#                         namespace, so nothing outside it is mounted. Used only by docker-compose.sandbox.yml.
set -euo pipefail

commit=8c7b0d245fcc96dcb12ded02e1c2a976933cda90
sha256=3320527d4568265ac97a077609b1bfd4cfd0d789eeb9239b7e094b1526675406
url="https://raw.githubusercontent.com/moby/profiles/$commit/seccomp/default.json"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
command -v jq > /dev/null || {
    echo "make_seccomp: jq is not installed" >&2
    exit 2
}
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl -fsSL --retry 3 --max-time 60 -o "$work/default.json" "$url"
echo "$sha256  $work/default.json" | sha256sum -c --quiet - || {
    echo "make_seccomp: $url does not match the pinned sha256" >&2
    exit 1
}

add() {
    jq --indent 1 --argjson names "$1" --arg why "$2" \
        '.syscalls += [{names: $names, action: "SCMP_ACT_ALLOW", comment: $why}]'
}

add '["clone", "unshare", "setns"]' "OpenCutRoom: Chrome's sandbox makes a user namespace" \
    < "$work/default.json" > "$here/seccomp.json"
add '["mount", "umount2", "pivot_root"]' "OpenCutRoom: bubblewrap mounts inside its user namespace" \
    < "$here/seccomp.json" > "$here/seccomp-sandbox.json"
echo "wrote $here/seccomp.json and $here/seccomp-sandbox.json from moby/profiles@${commit:0:12}"
