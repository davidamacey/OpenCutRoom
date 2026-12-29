# Scarlet pin

| Field | Value |
| --- | --- |
| Tag | `v0.1.1683` |
| Commit | `ed2f59bc5babc97b46fd71f44a5fc9bf9225596c` |
| Released | 2026-12-28 |
| Pinned | 2026-12-29 |
| Licence | MIT (Forward Future) |

`scarlet.pin` is the machine-readable copy that `prepare.sh` and the Dockerfile read.

## Update

1. In a worktree of the Scarlet checkout, on a new branch `opencutroom/fixes-<new tag>` made from the current fixes
   branch: `git rebase --no-update-refs --rebase-merges --onto <new tag> <old tag>`. `--no-update-refs` keeps the lane
   branches where they are. Read each conflict; run Scarlet's type check, lint and the tests of the patched files.
2. Change `tag` and `commit` in `scarlet.pin` and the table above.
3. `engine/export_patches.sh` (writes `patches/` from the branch), then `engine/prepare.sh` (rebuilds
   `engine/.scarlet/`).
4. Check the files copied from `apps/web/src/lib` against the new tag, `engine/check_copies.sh`, and put the new tag in
   their headers, `NOTICE` and the comments that name it.
5. Run the engine contract tests (plan §4.8). A failure stays on the old tag.

## Patches

Twenty-seven, in `patches/0001`–`0027`, one per merged fix lane of the Scarlet branch `opencutroom/fixes-<tag>`, written by
`engine/export_patches.sh` (which also checks that the tag plus the patches equals the branch). The owner cleared
fixing Scarlet's bugs and adding standard editor features (build plan §7). The first round's branch
(`opencutroom/fixes`) and its lane branches (`ocr/<lane>`) stay on `v0.1.1538`; an upstream PR, which needs the owner's
OK, takes its commits from the newest fixes branch. Any other patch is a last resort (plan §4.8) with a header that
says why.
