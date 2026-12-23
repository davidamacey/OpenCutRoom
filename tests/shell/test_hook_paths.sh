#!/bin/bash
# The shell test hooks of .pre-commit-config.yaml run when a file their tests read changes: a version bump, a documented
# installer URL or a compose file alone has to trigger them.
set -euo pipefail
# shellcheck source=tests/shell/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# hook_files ID: that hook's `files:` expression.
hook_files() {
    awk -v id="$1" '
        $1 == "-" && $2 == "id:" { inside = ($3 == id) }
        inside && $1 == "files:" { print $2; exit }
    ' "$ROOT/.pre-commit-config.yaml"
}

# triggers HOOK PATH...: check that a change of PATH alone runs HOOK.
triggers() {
    local hook="$1" expression path
    shift
    expression="$(hook_files "$hook")"
    for path in "$@"; do
        check "$hook runs for $path" yes "$([[ -n "$expression" && "$path" =~ $expression ]] && echo yes)"
    done
}

# test_setup.sh: the installer's version, the documented URLs and the files the one-liner fetches.
triggers shell-scripts-test VERSION README.md docs-site/docs/installation/install.md docs-site/docs/operations/update.md
# test_opencutroom.sh, test_fresh_install.sh and this file.
triggers shell-scripts-test docker-compose.yml scripts/test/fresh_install.sh .pre-commit-config.yaml
# test_version.sh and test_bump_version.sh.
triggers release-scripts-test VERSION frontend/openapi.json crates/cutroom-server/openapi.json \
    scripts/release/bump_version.sh tests/shell/test_bump_version.sh
finish
