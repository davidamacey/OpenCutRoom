---
name: fill-gap
description: "Fill a gap in the edit with a short generated clip that matches the shots around it: reads the frames on both sides, generates from the frame before the gap, checks the result and places it at the gap's exact length for review."
category: Story and pacing
---

# Fill a gap

`/fill-gap` puts a short generated clip where the edit has a hole, or where the editor marks a spot. It runs on a shared GPU and takes minutes, so make one clip per gap and only for the gaps the editor means.

## Find the gap

- Read the edit (`timeline_get`). Use the gap the editor selected or pointed at; otherwise list the gaps on the main video track. With several, or none, ask which spot with `task_question`.
- Note the gap's start, length, track, and the edit's frame shape.

## Look at both sides

- Look at the last moment before the gap and the first after it (`timeline_frame` at width 640), and read what is said around it (`timeline_transcript` with `detail` `lines`).
- Write one prompt that carries what matters across the gap: place, light, weather, lens and camera movement, and what plausibly happens between the two shots. Prefer scenery, hands, objects and the setting over faces. Never invent words someone says, and never generate a picture of a real person doing something they did not do.

## Generate

- Call `generate_video` with `from_frame` set to the edit's `version` and a `time` just before the gap starts, `seconds` no shorter than the gap, and `size` matching the edit's shape (960x544 landscape, 544x960 portrait).
- When a shot follows the gap, also set `to_frame` to the same `version` and the time the gap ends, so a model that can end on a picture (see its capabilities in `list_creative_models`) leads into it; ask for `seconds` equal to the gap then, or the clip is cut before it gets there. Other models ignore it, so the prompt has to carry the way into the next shot.
- If the answer says it is still running, call `generate_video` again with only `job_id`. Never start a second clip for the same gap while one is running.
- `list_creative_models` shows what is available if the default model is not.
- When there is no frame before the gap (the gap opens the edit), generate without `from_frame` from a description of the first shot after it.

## Place it

- Wait for the file (`media_wait`), look at it (`media_frame`). If it does not match, say what is wrong and offer one more try; do not place it.
- Place it with `timeline_propose` as a suggestion for review: fill exactly the gap (`sourceIn` 0, `sourceOut` the gap's length), on the gap's track, with its sound muted unless the editor asked for it. Say in the change that the clip is generated.
- If a generated clip cannot fit the scene, offer the plain alternatives instead: close the gap, or hold the last frame.
