# Scarlet pin

| Field | Value |
| --- | --- |
| Tag | `v0.1.1538` |
| Commit | `5f61e496da6fb2df0d63c22e9ae27bfe1c0f21ab` |
| Released | 2026-12-21 |
| Pinned | 2026-12-22 |
| Licence | MIT (Forward Future) |

`scarlet.pin` is the machine-readable copy that `prepare.sh` and the Dockerfile read.

## Update

1. Change `tag` and `commit` in `scarlet.pin` and the table above.
2. `engine/prepare.sh` (rebuilds `engine/.scarlet/`).
3. Run the engine contract tests (plan §4.8). A failure stays on the old tag.
4. Check the files copied from `apps/web/src/lib` against the new tag: `engine/check_copies.sh`.

## Patches

Thirteen, in `patches/0001`–`0013`, one per merged fix lane of the `opencutroom/fixes` Scarlet branch, written by
`engine/export_patches.sh` (which also checks that the tag plus the patches equals the branch). The owner cleared
fixing Scarlet's bugs and adding standard editor features (build plan §7); each lane branch `ocr/<lane>` is kept for
an upstream PR, which needs the owner's OK. Any other patch is a last resort (plan §4.8) with a header that says why.
