---
name: music-fit
description: "Fit a song to the length of the video: whole bars come out of its middle, so it keeps its intro and its real ending, for review."
category: Sound
---

# Fit the music to the video

The song ends with the picture instead of being cut off or faded out. Nothing is sped up or slowed down.

## Which song, which length

- Look at the timeline with `timeline_get`. The song is the one the request names, else the clip on the track named Music.
- A song in the project that is not placed yet is fitted and placed in one go: give its `media_id`, and where it starts.
- With no song in the project, `list_music` shows the family library's and `add_music` copies one in: say which one and its licence. Choose one longer than the video.
- Without a length in the request, the song is fitted to the end of the picture.

## Fit it

Call `fit_music` with the song's `clip_id` or `media_id`, and the length only when one was asked for. It measures the bars itself. The result is within half a bar of the length.

- Too short a song is refused: offer a longer one. Do not loop it.
- Where the bars cannot be told from the sound, it cannot be cut on them. Say so, and offer a short fade at the end of the picture instead.
- Fit the music last. A later change to the length of the video needs it done again; a song fitted before can be fitted again.

## Before you hand it back

The change waits for the editor's review. Say in a sentence how long the song runs now, where the join is, and that the join has not been heard.
