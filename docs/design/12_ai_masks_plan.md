# AI masks: find, follow, use

2026-12-28. Takes over the contract and order of [plan 07 wave 8](07_upstream_and_ai_media_plan.md); its lane cards
stay the detail for files and tests, changed as section 6 says. Decision D6 holds: OpenProcessor does the
segmentation, and no weights are committed, put in an image or shipped by us.

## 1. What the professional editors do

Read from the vendors' own pages on 2026-12-28 (sources at the end). Resolve (Magic Mask 2, Studio only), Premiere
Pro 26 (Object Mask, beta), After Effects 26.2 (Object Matte), Final Cut Pro 11 (Magnetic Mask) and CapCut all have
it. What two or more of them share is our baseline:

| Control | In this plan |
| --- | --- |
| Click to pick, add and take away clicks, box | yes |
| A word ("the dog") | yes, where the engine has a model for it |
| Brush touch-up | later (phase E) |
| Follow forwards, backwards or both; show the followed range; cancel | yes |
| Correct on any frame, then follow again | yes |
| Feather, grow and shrink, invert | yes |
| Tint over the picture, or the matte in black and white | yes |
| Fast or better; steadying between frames | yes, as far as the model offers it |
| The result is kept, not computed again | yes |
| Cut out, or limit effects and grades to inside or outside | yes |

"Keep the object in frame" (reframing by the followed box) is ours; it was not compared.

## 2. The three parts and who builds them

| Part | OpenProcessor (new engine) | OpenCutRoom |
| --- | --- | --- |
| **Find**: one frame, click, box or word, the mask at once | a prompt call that takes points and a box, not only text | click on the paused picture, tint it |
| **Follow**: the same object through a range, with corrections | a video call that keeps the object's number and answers a mask per frame | job, progress, cancel, "fix from here", keeping results |
| **Use** | nothing | the engine takes a matte; cut out, blur or grade inside or outside, keep in frame; export |

### Where OpenProcessor is today

Read on branch `int/engine-speed` (`37a_op_vision_v1_draft.md`, plan 34). None of it is released.

- `Segment`: one mask per **detected class**, 160×160 bits over the box, stills. The branch in the engine is not
  built.
- `SegmentPrompt`: **text** prompts only, boxes and outlines, from a SAM 3 side service.
- `AnalyzeVideo` with `tracks`: **follows detected objects** across frames, box only, with a track number.

So following boxes is in their contract already. What is missing is points and a box as prompts, a mask on each
followed frame at full size, and starting a track from the user's own pick.

## 3. What we ask of the engine

Theirs decides the shape; our adapter follows it.

1. **One frame:** image, points (`x`, `y` from 0 to 1, keep or leave out) and/or a box and/or text; up to 4 objects.
   Answers per object a score, box and mask at the image's size. Fast enough to feel like a click (about a second).
2. **A range of a video:** video, start and end time, objects with prompts at a time, direction (forward, back, both),
   quality (fast, better). A stream in media order: per frame the time, and per object its number, box, score,
   whether it is visible, and the mask. A later call with more points corrects it.
3. **The mask:** run-length encoded bits at the frame's size (the COCO form that CVAT and OpenShot use). An outline or
   the 160×160 grid is not enough: they lose holes, parts and hair. A soft edge, if an edge model is added later, is
   an 8-bit grey picture.
4. **Frame times** are the media's own, so a variable frame rate stays in step.
5. Busy answers with when to try again; cancel stops the work; long ranges are bounded (we will ask for at most 60 s
   a call); memory per followed object does not grow with the length of the clip.
6. The abilities list says which of these it has and which prompts its model takes.

## 4. Models

For OpenProcessor to choose and measure. Licences and figures are from the projects' own pages, not measured by us.

| Use | Model | Why | Watch |
| --- | --- | --- | --- |
| Default: click, box, follow | **SAM 2.1** | Apache-2.0 code and weights, memory across frames, NVIDIA publishes an ONNX to TensorRT path for all its video parts (DeepStream `tools/sam2-onnx-tensorrt`) | long-video memory must be pruned |
| Fast preview | EdgeTAM | Apache-2.0, built for speed | quality and export to be tried |
| Word prompts | SAM 3.1 | takes text | its own licence, gated: the user accepts and downloads it, as with SAM Audio |
| Edge pass, later | BiRefNet-matting or ViTMatte | MIT, hair and soft edges | per frame, so check for flicker |

Not used: MatAnyone, SAM2Matting, VideoMaMa and DEVA (non-commercial); Robust Video Matting (people only).

## 5. Open-source projects to follow

| For | Project | What to take |
| --- | --- | --- |
| The workflow | Kdenlive `data/scripts/automask` | prompts per frame, preview, then "generate"; the model in its own process; a mask video applied as alpha |
| Following and storage | OpenShot 4 `ObjectMask`, `objdetectdata.proto` | seed one frame, propagate, keep run-length masks |
| Model serving | NVIDIA DeepStream SAM 2 tool; `usls` | export and TensorRT |
| Rust tracker design | `sam3rs` | reading only: young and small |

Licences are checked before any code is copied; Kdenlive is GPL, which fits our AGPL with its notice kept.

## 6. Build order

| Phase | What | Needs | Lanes |
| --- | --- | --- | --- |
| **A** | The editor takes a moving matte; the page to ask, see, correct and use it; a stand-in that answers with a made-up moving shape | nothing outside this repo | `mask-contract` (seam), `matte-engine`, `ai-masks`, `mask-fixture` |
| **B** | Keep in frame from their tracked boxes | their `AnalyzeVideo` released | part of `ai-masks` |
| **C** | Click a frame and see the real mask | ask 1 | OpenProcessor adapter |
| **D** | Follow the mask through the clip | ask 2 and 3 | the same adapter |
| **E** | Brush, edge pass, export of a cut-out as ProRes 4444 with alpha | D | later |

Changes to plan 07's wave 8 cards:

- `mask-service` keeps only its **stand-in** (`mask-fixture`). The real half (SAM 3 through `sam3rs`) is dropped: the
  engine gets segmentation itself, so a second implementation would be thrown away.
- The result is a run-length mask per frame; OpenCutRoom makes the grey matte video with FFmpeg. A service may send
  the video instead.
- `ai-masks` gains direction, fast or better, and the followed range shown on the clip.
- `matte-engine` no longer waits for adjustment and compound clips, which are not scheduled.

**Export:** no editor exchange format carries an editable mask (Final Cut leaves Magnetic Masks out of its XML;
OpenTimelineIO has no mask type). The film has it baked in; the XML exports list it as left out.

## 7. Standards and checks

`rules/rust.md`, `svelte.md`, `api.md` apply; SQL only if masks are recorded in our store (`database.md` on SQLite).
Each lane: a test seen failing first, hooks, no weights. The wave: matte frames checked pixel by pixel after trim,
speed, reverse and preview copies; timelines without a matte render as before; a browser test on the stand-in (click,
mask, cut out, undo, export, the hole is in the exported frame); the live test against OpenProcessor when phase C
exists. Pictures sent to the engine are only those the user picks, and it runs on the user's own computer or one they
name.

## 8. Sources

- Blackmagic, Resolve 20 and 21 new features guides; Adobe blog 2026-01-20 and helpx object masking pages; Apple
  support 102825 and the Magnetic Mask guide pages; CapCut's background removal page.
- github.com: KDE/kdenlive, OpenShot/libopenshot, OpenShot/openshot-onnx, cvat-ai/cvat, facebookresearch/sam2, sam3
  and EdgeTAM, NVIDIA/DeepStream, jamjamjon/usls, avencera/sam3rs, ZhengPeng7/BiRefNet, hustvl/ViTMatte.
