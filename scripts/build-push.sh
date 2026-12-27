#!/bin/bash
# Build the OpenCutRoom image, check what it holds, scan it with Trivy and push it to Docker Hub. Nothing is pushed
# unless scripts/release/check_image_contents.sh and scripts/release/trivy_gate.sh both pass.
#
# Usage: ./scripts/build-push.sh [options]   (or ./opencutroom.sh push [options])
#   --version=X.Y.Z    version tag, besides :latest (default: the VERSION file)
#   --no-latest        leave :latest where it is (the release round, beside a live instance)
#   --no-push          build and check only
#   --help             this text
# The image is <repository>/opencutroom; CUTROOM_REPOSITORY sets the repository (default davidamacey).
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."
# shellcheck source=scripts/common.sh
source scripts/common.sh

image="${CUTROOM_REPOSITORY:-davidamacey}/opencutroom"

main() {
    local push=true latest=true version
    version="$(< VERSION)"
    while (($# > 0)); do
        case "$1" in
            --version=*) version="${1#*=}" ;;
            --no-push) push=false ;;
            --no-latest) latest=false ;;
            --help | -h)
                sed -n '2,10p' scripts/build-push.sh
                return 0
                ;;
            *) die "unknown option: $1" ;;
        esac
        shift
    done
    [[ -n "$version" ]] || die "the version is empty"

    require_docker
    command -v trivy > /dev/null 2>&1 || die "trivy is required: https://trivy.dev/latest/getting-started/installation/"

    log_header "$image:$version"
    # The published image never holds Claude Code (Dockerfile, CLAUDE_CODE_VERSION); the contents check enforces it.
    local tags=("$image:$version") tag args=()
    [[ "$latest" != true ]] || tags+=("$image:latest")
    for tag in "${tags[@]}"; do args+=(--tag "$tag"); done
    docker build --target runtime --build-arg CLAUDE_CODE_VERSION= "${args[@]}" .
    scripts/release/check_image_contents.sh "$image:$version"
    scripts/release/trivy_gate.sh image "$image:$version"

    if [[ "$push" != true ]]; then
        log_success "Built and checked: ${tags[*]}"
        return 0
    fi
    for tag in "${tags[@]}"; do docker push "$tag"; done
    log_success "Pushed: ${tags[*]}"
}

main "$@"
