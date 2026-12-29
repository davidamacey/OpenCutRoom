# 17. Adjustment clips: transform, blend and mask

**Status (2026-12-28):** built (engine patch `0023` and the page), ships in 0.4.0. Not built: what "What is left out"
lists.

Adjustment clips (engine patch 0020) carry colour and effects and a strength. This adds what the editors people come
from also put on one. Lane `adjust-extras`; engine lane `ocr/adjust-extras`, exported as the next patch.

## What the other editors do

| Editor | On an adjustment clip | Source |
| --- | --- | --- |
| Final Cut Pro | colour corrections, blurs and **masks**; the built-in effects **scale, position, rotation** and distortion; transitions. "Effects applied to an adjustment clip are applied to all clips below it in the timeline" | [Add adjustment clips](https://support.apple.com/guide/final-cut-pro/verfda63436e/mac), read 2026-12-28 |
| DaVinci Resolve | "Inspector parameters including **Composite, Transform, Cropping**, and Dynamic Zoom", Resolve FX, Fusion effects, "Color page grading and sizing" | Resolve 17 reference manual, chapter 46, page 791, read 2026-12-28 |
| Premiere Pro | **blend mode under Opacity**, "equivalent to duplicating a clip in a video track over an existing clip, and then changing its blend mode"; a **transform effect** that scales or rotates everything below, animated over many clips; Motion on the layer changes the area it covers | [Create](https://helpx.adobe.com/premiere/desktop/add-video-effects/apply-video-effects/create-adjustment-layers.html) and [resize adjustment layers](https://helpx.adobe.com/premiere/desktop/add-video-effects/apply-video-effects/resize-adjustment-layers.html); the site refuses automated reading, so this is from search extracts, not the pages |

None of these pages says what shows where a picture made smaller no longer reaches, or lists what is refused. Those are
our decisions, below.

## What is built

In the order it is drawn, the same as on a recording: effects, transform, mask, strength, blend.

- **Transform:** place, size, angle and crop of everything under the clip taken together as one picture, with the same
  keys as a recording's. Where the picture no longer reaches, the video's background shows (not a second, unmoved copy
  of the picture). Captions and the tracks above stay where they are.
- **Mask:** a line, circle or rectangle, with keys, so it can move. Inside it the clip's look and transform show;
  outside it the pictures are unchanged. This is the moving window.
- **Blend:** how the changed picture mixes with the unchanged one. With nothing else set, that is the picture blended
  with itself, as in Premiere.
- **Strength** (there already) is the opacity of all of that.

## What is left out

| Left out | Reason |
| --- | --- |
| Chroma key | what it makes see-through shows the same picture again, unkeyed, so nothing changes |
| Steadying | it follows one recording's shake; over several shots every cut reads as a jump |
| A tracked window in the grade, a subject mask | both follow a subject through one recording; the clip's own mask moves by keys |
| A track's own effects | they are for the pictures on the track, which already have them; Final Cut has no tracks to set them on |
| Mirror, corners, border, shadow in the transform | mirror is already an effect an adjustment clip carries (`flip`, set by the assistant; the inspector has no control for it); the rest dress a layer, and this clip has none |
| Distortion, transitions | our clips have no distortion; strength keys fade a look in and out |

## Engine (`ocr/adjust-extras`)

| Part | Files | Change |
| --- | --- | --- |
| Timeline | `packages/timeline/src/{timelineSchema,adjustmentClips,ops,compoundPlay,changedSpots,handoff}.ts` | `transform` (only what a keyframe can move; anything else is refused), `mask`, `keyframes`, `blendMode`. Keys follow a trim, a split, a stretch cut out under it, a rejoin and a retimed compound clip. `changesUnder` says whether it draws anything |
| FFmpeg | `packages/render/src/graph.ts` (`adjust`) | the stack goes through the effects, then the transform that recordings use (`smoothTransformStages`, `transformChain`) onto the video's background, then mask, strength and blend through the shared `overlay`. In a compound clip drawn on its own the see-through part moves with the picture |
| GPU helper | `packages/render/src/{nativePlan,nativeMotion}.ts` | a plain punch-in (size and place only, unturned, full strength, no uncovered edge) is laid on every layer under it, so the helper keeps drawing it. Everything else still goes to FFmpeg |
| Section cache, estimate | `segmentKey.ts`, `renderEta.ts` | sections are told apart by where in a move they start |
| Assistant | `packages/mcp/src/{timeline-validation,analysis,timeline-tools}.ts`, `packages/shared/src/editKind.ts`, `apps/server/src/services/playedLayers.ts` | the tool text says it, summaries list it, a changed zoom or mask is a changed layer |

The preview is one of the two render paths above, so it needs nothing of its own. HDR goes through the same steps in
ten bits. EDL, OTIO, Final Cut and Premiere files still leave the clip out: their notes also name a transform, mask or
blend. Our imports lay the open mix's adjustment clips back with all of it.

## Here

- `frontend/src/lib/inspector/{ops,keys}.ts` take either kind of clip; `PictureSection.svelte` shows **Position and
  crop**, **Mask** and **Blend** for an adjustment clip, without what is left out. `ClipBlock` names them;
  `shownAdjustments` counts a clip that only moves or blends.
- `cutroom-mcp` passes timeline edits through to the engine's tools and needs no change.
- `docs-site` (`timeline-and-transcript.md`, `exports.md`), `CHANGELOG.md`, the handoff row.

## Tests

| What | Where |
| --- | --- |
| Schema, keys through every edit | `packages/timeline/src/adjustment.test.ts` |
| Real frames, pixels checked: two tracks zoomed as one, the uncovered part is background, a moving zoom from any section start, a moving mask, each blend against the same clip duplicated, strength, HDR, inside a compound clip | `packages/render/src/adjustment.test.ts` |
| Helper: a zoom over a clip gives the layer that the clip's own zoom gives | the same |
| Inspector ops and controls | `ops.test.ts`, `keys.test.ts`, `ClipInspector.test.ts` |
| In the browser, to the exported film | `frontend/e2e/adjustment.spec.ts` |
