---
name: beat-cut
description: "Cut the footage to a music track: reads its beats and bars, chooses the strongest shots and places every picture cut on a beat, for review."
category: Story and pacing
on-request: add-captions, music-under-speech
---

# Cut to the beat

A montage in which every picture cut lands on a beat of the music. The request says which music, how often to cut and how long to run.

## The music

- Use the music file the request names. Otherwise take the one music file in the project (`project_get`); with several, ask which with `task_question`. With none, say so and stop: never invent music.
- Read it with `music_beats`. Its times are seconds of the music file; where the music sits on the timeline decides where each beat falls (`timeline_at`).
- Cut as often as asked: every beat, every bar (the downbeats) or every two bars. Where the meter is unclear, count beats instead of bars. Where no steady tempo is found, say so and ask whether to cut on the section changes instead.

## The shots

- Look before choosing: many files at once with `frame_contact_sheet_batch`, one moment with `media_frame`. Work only on the selected clips or the marked stretch when the request names them.
- Take sharp, steady, lively moments. Leave out blurred, dark, accidental and repeated ones.
- One shot fills each slot. Vary wide, medium and close, and do not put two nearly identical framings side by side.
- Longer holds in quiet sections, shorter ones in the loud ones, always a whole number of beats.
- With fewer good shots than slots, hold each longer or end earlier. Do not repeat a shot to fill time.

## Place it

- Put the edit together with `timeline_propose`: each shot starts and ends on a beat, rounded to the frame; the music runs underneath on an audio track; the shots' own sound is muted unless the editor asks to keep it.
- Where the editor keeps speech, never cut a line mid-sentence, and dip the music under it (/music-under-speech).
- End on a downbeat, with a short fade of the music.
- Captions only when asked (/add-captions).

## Before you hand it back

Check with `timeline_get` that every picture cut is on a beat and there are no gaps, and look through the result (`frame_contact_sheet_batch`; single moments with `timeline_frame` at width 640). Say in a sentence the tempo you found, how often it cuts and how long it runs.
