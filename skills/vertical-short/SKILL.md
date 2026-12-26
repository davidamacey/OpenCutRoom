---
name: vertical-short
description: "Make a vertical version of the edit in a mix of its own: picks the moment when a length is given, keeps the speaker's face in frame, punches in across cuts and captions it."
category: Getting started
on-request: add-captions
---

# Vertical version

Reframe the edit for a phone without touching the wide one. The request gives the shape, the length if any, and whether to caption it.

## Work in a mix of its own

- Read the mix that is open (`project_get`, and `timeline_transcript` with `detail` `lines`; ask for `words` only from a second or two around a cut).
- When it is not already in the requested shape, make a new mix with `version_create`: a plain name, the requested `aspect`, `skills` naming vertical-short, and an `instruction` that carries the whole request, because the new mix's run does not see this chat: the shape, the length, captions or none, and the exact start and end of the marked stretch or selected clips when there is one. Then stop and say the version is being built in Mixes. Leave the open mix as it is.
- When it is already in the requested shape, do the rest here.

## Choose what plays

- With no length given, keep the whole edit and only reframe it.
- With a length, read the whole edit and keep one moment that stands on its own, opening on its strongest line and ending on its payoff, within that length (`timeline_first_cut` from one recording, else `timeline_propose`). Every word that stays plays whole.

## Keep the face in frame

- Find the faces in each recording (`faces`), then frame with `timeline_framing`: eyes about a third down, the whole head and chin inside the frame, the picture filling the shape with no bars.
- Follow the face where it moves; with two people, frame whoever is speaking, or stack both when they trade quickly.
- A screen recording or wide view that breaks when cropped stays whole in the middle of the frame, or is framed on the part being used.
- Punch in and out across cuts and on the lines that matter (/punch-in), tighter than in a wide video.

## Captions

Unless the request says none, caption it (/add-captions): large, a few words at a time, a little below the middle, clear of faces, the bottom fifth and the right edge, where phone apps put their buttons. Do not add a second set over captions already burned into the picture.

## Before you hand it back

Look through the whole version (`frame_contact_sheet_batch`; single moments with `timeline_frame` at width 640): no face cut off, no empty edge, every caption readable. Check the joins (`timeline_join_audit`). Say in a sentence what the version shows and how long it is.
