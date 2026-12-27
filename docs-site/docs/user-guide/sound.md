# Sound levels and loudness

Under the player, a row shows how loud the cut is.

## Level meters

The two bars are the left and right side of what the player is playing, from -60 to 0 dBFS. The filled part is the
RMS (average) level, the thin mark is the peak, and the number beside them is the highest peak of the last moment. The
mark turns amber above -6 dB and red above -1 dB. A steady sine at -12 dB reads -12 dB as a peak, and its average sits
3 dB lower.

**Meters** turns them off and on; your browser remembers the choice. The meters read the programme player, not the
source monitor. On a phone or tablet they start off, because with them on the sound goes through the browser's audio
engine, and an iPhone or iPad then stays silent while its silent switch is on. To undo that, turn the meters off and
reload the page.

## Loudness of the whole video

**Measure loudness** asks the engine to render the finished soundtrack and measure it, in LUFS (EBU R128), the figure
platforms set their targets in. A long video takes a while. The result belongs to the cut it was measured on; after
another edit it says "before the last edit", and you can measure again. To change the level, set the video's loudness
under Sound in the Clip panel.
