# The mask contract

**Status (2026-12-28):** our side is built (`crates/cutroom-suite/src/masks/`, 0.4.0). Only the browser tests' stand-in answers it; no real service does yet.

2026-12-28. What OpenCutRoom asks of a service that finds and follows a subject, and what the parts of
[plan 12](12_ai_masks_plan.md) hand each other. Theirs decides: when OpenProcessor's engine takes another shape, only our
adapter to it changes. The stand-in of the browser tests speaks this one.

The types are in `crates/cutroom-suite/src/masks/`. The examples below are files in
`crates/cutroom-suite/tests/fixtures/masks/`; the tests beside the types read and write each of them.

## 1. What holds everywhere

- **The picture is the one displayed**: after the file's rotation is applied, before the clip's crop and framing, at the
  file's full size. `x` runs right and `y` runs down, from 0 at the left and top edge to 1 at the right and bottom edge.
  A box is its edges `x1`, `y1`, `x2`, `y2`.
- **Times are whole microseconds from the file's start**, which is second 0 of Scarlet's `sourceIn`: `ffprobe`'s
  `format.start_time` is taken off, so a file whose first timestamp is not 0 still starts at 0. A frame's time is
  its own presentation time, never its number divided by a rate, so an uneven frame rate stays in step.
- A time in a request means the frame shown then: the last one that starts at or before it.
- **Objects** have numbers the caller chose, from 1. Every answer lists every object asked for, in the order of the
  request. `"seen": null` means hidden, out of the picture, not found or not followed that far.

### The mask

```json
{ "height": 4, "width": 8, "counts": [9, 2, 2, 2, 17] }
```

Run lengths as COCO's uncompressed form has them:

- Pixels are taken **column by column**, each from top to bottom, the columns from left to right. Pixel `n` is in column
  `n / height`, row `n % height`.
- The first count is of pixels **outside** the object; it is 0 when the first pixel is inside. Then inside, outside, and
  so on. No other count is 0.
- Counts are plain numbers, not COCO's packed text. They add up to `height * width`.
- `height` and `width` are the displayed picture's, and the same in every frame.

The example is this picture, 8 wide and 4 high:

```text
. . . . . . . .
. . # # . . . .
. . # # . . . .
. . . . . . . .
```

A service that answers rows first, a grid or packed text is translated by its adapter; nothing past the adapter sees
another form.

## 2. The service

JSON over HTTP. No key: it runs on the user's own computer or one they name. Its address is the setting `masks_url`
(`CUTROOM_MASKS_URL`).

| Call | Sent | Answered | Example |
| --- | --- | --- | --- |
| `GET /v1/masks` | nothing | what it can do now | `abilities.json` |
| `POST /v1/masks/find` | `multipart/form-data`: `request` (JSON), then `frame` (a JPEG or PNG, as displayed) | the objects in that picture | `find_request.json`, `find_answer.json` |
| `POST /v1/masks/follow` | `multipart/form-data`: `request` (JSON), then `file` (the video) | a stream, one JSON object a line (`application/x-ndjson`) | `follow_request.json`, `follow_answer.ndjson` |

**Prompts.** Each object has clicks (`keep` true for what belongs to it, false for what does not), a box, words, or
several of these together. For a follow each prompt has the time of its frame, inside the range, one prompt a frame,
earliest first. A correction is the same call with all the prompts, the new one among them.

**Range.** Every frame with `start_us <= time < end_us`, none left out. `forward` answers from the first prompted frame
on, `back` up to and including the last prompted one, `both` the whole range.

**Stream.** Lines in media order: a `frame` each, then one `done` with the number of frames. An object that is hidden for
a while is `null` in those frames and keeps its number when it is back (`follow_hidden.ndjson`). When the service stops
early, `done` has `cut_short` with the time of the first missing frame and a reason (`follow_cut_short.ndjson`). A
stream that ends without `done` failed. Closing the connection cancels the work.

**Errors.** `{"error": {"code", "message"}}` with `bad_request` (400), `not_able` (409), `busy` (429) or `internal`
(500). Busy has `Retry-After` and `retry_after_s`, both in seconds (`busy.json`).

| Bound | Value |
| --- | --- |
| objects in a call | 4 |
| range of a follow | 60 s |
| clicks in a prompt | 64 |
| prompts of an object | 64 |
| words | 200 characters |
| a side of the picture | 16,384 pixels |

## 3. In our code

`MaskProvider` is what an adapter implements: `abilities()`, `find(frame, subjects)` and
`follow(file, range, subjects)`. A follow answers a stream of frames, not the lines above: a cut-short or broken stream
is an error as its last item, so nobody can take part of a range for the whole. Dropping the stream cancels.

The page uses these routes of `cutroom`, with the same prompts, objects and masks:

| Route | What |
| --- | --- |
| `GET /api/masks` | `ready`, else the `reason`; and the abilities |
| `POST /api/projects/{pid}/masks/find` | a media item, a time, subjects; answers the masks with the frame's own time |
| `POST /api/projects/{pid}/masks/follow` | a clip, subjects, direction, quality, use; starts a job |

The page may give a subject several marks on one frame of the file (in slow motion two frames of the timeline show one):
`cutroom` sends the service one prompt a frame, with the clicks of all of them. Of two clicks at the same spot, and of
two boxes or two descriptions, the later one counts.

The follow job's `result` is `{"media_id", "change_id", "start_us", "frames"}`: the mask video, the change proposed for
review, the time of its first frame and how many it has. Without an address the first answers `ready: false` and the
others 409 with the same sentence.

## 4. On the clip

`subjectMask` on a video clip (Scarlet patch 0017), drawn by patch 0019.

| Field | What |
| --- | --- |
| `mediaId` | the mask video, an item of the project's media: grey, white inside, at the displayed picture's size |
| `sourceStart` | the second of the clip's file at which the mask video's first frame sits; below 0 when the file is a copy of a later part, as smooth motion makes |
| `use` | `cutout` (default) shows the subject alone; `effects` limits the clip's picture effects to it |
| `invert` | everything but the subject instead; false by default |
| `feather` | soft edge, 0 to 0.1 of the picture's shorter side; 0 by default |
| `grow` | moves the edge out, or in when negative: -0.05 to 0.05 of the shorter side; 0 by default |

- The mask video's time `t` is second `sourceStart + t` of the clip's file. Trims, slips, splits, speed and reverse
  leave the field as it is.
- Several followed objects make one mask: their union.
- `updateClip` with `subjectMask: null` takes it off. So does another `mediaId` without a `subjectMask` in the same
  patch: whoever swaps a clip's file and wants to keep the mask sends it again, with `sourceStart` moved to the new
  file's clock.
- Two edits made at the same time, one swapping the file and one setting the mask, are a conflict, not a merge.
- Fractions, not pixels, so a preview copy and the film look alike.

How it is drawn:

- Each picture that is read gets the mask picture of its own second, before anything moves it in time.
- `cutout` comes after the clip's colours and effects and before its crop, size and place. What was see-through stays so.
- `effects` limits the clip's own picture effects. Its track's effects, a flip and `stabilize` still reach the whole
  picture. On a clip without picture effects it draws nothing different.
- `stabilize` on a cut-out is left out with a warning: the mask cannot follow what it moves.
- Outside the mask's length its first or last picture is held, with a warning when the clip plays more than about a frame
  past it. A mask that is not in the project any more is left out, also with a warning.
- `feather` is the width from clear to solid, centred on the edge.
- A mask video is read from the key picture before the moment that is needed: short distances between key pictures keep
  scrubbing quick. It needs no preview copy. Video range and full range both work.
