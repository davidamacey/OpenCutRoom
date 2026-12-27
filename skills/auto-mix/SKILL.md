---
name: auto-mix
description: "Even out the voices, dip the music under speech and bring the finished mix to the loudness of its platform, for review."
category: Sound
---

# Automatic mix

Sound only: cut nothing and change no picture.

## Measure first

- Measure the finished mix with `mix_loudness`: its loudness, true peak and noise.
- Read where people speak with `timeline_transcript`, and the tracks with `timeline_get`. `media_profile` tells about one file.

## Balance

Make the changes with `timeline_propose`:

- Match the voices to each other with clip volume. Keep a whisper quieter than a laugh.
- Where a voice jumps out or drops away, use gentle compression, about 2:1 to 3:1.
- Dip music under speech with a `duckUnderSpeech` step on each music clip, about 18 dB down unless the music needs more.
- Keep effects behind speech. Use noise reduction only where the measured hiss calls for it.
- Keep manual sound settings the editor made unless they cause the problem.

## Set the loudness

Match the whole mix to the loudness the request names, with true peaks at or below -1 dBTP. Measure again with `mix_loudness` and adjust once more if it misses by over 1 LU.

## Before you hand it back

Say the loudness and true peak before and after, and what you changed. You have measured the sound but not heard it, and say so.
