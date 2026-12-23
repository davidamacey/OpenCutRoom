#!/usr/bin/env bash
# Write engine/patches/ from the Scarlet fixes branch: one patch per merged fix lane, in merge order, so that the
# pinned tag plus the patches equals the branch byte for byte. Then prove it on a fresh copy of the tag.
#   engine/export_patches.sh [scarlet-repo] [branch]   defaults: $SCARLET_REPO or ../scarlet, opencutroom/fixes
# The lane branches (ocr/<lane>) keep one commit per fix; those, not these patches, become upstream pull requests.
set -euo pipefail

# From a git hook, git's own variables (GIT_DIR, GIT_INDEX_FILE...) would point every git call here at that repo.
while read -r var; do unset "$var"; done < <(git rev-parse --local-env-vars)

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="${1:-${SCARLET_REPO:-$here/../../scarlet}}"
branch="${2:-opencutroom/fixes}"
tag="$(sed -n 's/^tag=//p' "$here/scarlet.pin")"
out="$here/patches"
work="$(mktemp -d "$here/../.claude/tmp/export-patches.XXXXXX")"
trap 'rm -rf "$work"' EXIT

git -C "$repo" merge-base --is-ancestor "$tag" "$branch" || {
    echo "$branch does not start from $tag" >&2; exit 1
}
mkdir -p "$out"
find "$out" -maxdepth 1 -name '*.patch' -delete

prev="$tag"
n=1
while read -r merge; do
    lane="$(git -C "$repo" log -1 --format=%s "$merge" | sed -n 's/^Merge ocr\/\([a-z0-9-]*\) .*/\1/p')"
    [[ -n "$lane" ]] || {
        echo "merge $merge is not a lane merge (Merge ocr/<lane> ...)" >&2; exit 1
    }
    file="$(printf '%s/%04d-%s.patch' "$out" "$n" "$lane")"
    {
        echo "Scarlet fixes from lane $lane (branch ocr/$lane), merged into $branch at $(git -C "$repo" rev-parse --short "$merge")."
        echo "Commits:"
        git -C "$repo" log --format='  %h %s' --no-merges "$prev..$merge"
        echo "---"
        git -C "$repo" diff --binary "$prev" "$merge"
    } > "$file"
    prev="$merge"
    n=$((n + 1))
done < <(git -C "$repo" rev-list --first-parent --reverse --merges "$tag..$branch")

[[ "$(git -C "$repo" rev-parse "$prev")" == "$(git -C "$repo" rev-parse "$branch")" ]] || {
    echo "$branch has commits after its last lane merge; merge them as a lane first" >&2; exit 1
}

mkdir -p "$work/tree" "$work/want"
git -C "$repo" archive "$tag" | tar -x -C "$work/tree"
git -C "$repo" archive "$branch" | tar -x -C "$work/want"
for patch in "$out"/*.patch; do
    [[ -e "$patch" ]] || continue
    (cd "$work/tree" && GIT_CEILING_DIRECTORIES="$work" git apply -p1 "$patch")
done
diff -rq "$work/tree" "$work/want" > /dev/null || {
    echo "patched $tag differs from $branch" >&2; exit 1
}
echo "wrote $((n - 1)) patch(es); $tag plus patches equals $branch"
