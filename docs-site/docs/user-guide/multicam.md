# Cutting between cameras

For a moment filmed by more than one camera: line the files up once, then watch them side by side and cut as you go.

The **Cameras** tab appears beside the player once the project has two video files.

## Sync the cameras

Tick the files that are cameras, two to nine, and press **Sync the cameras**. The request goes to the [assistant](editing-with-the-assistant.md), which lines the files up by their sound, together with any separate microphone recordings of the same moment. It **replaces the cut of the mix you have open**, so check the result in **Review**. A camera with no sound in common with the others needs you to tell the assistant where it starts.

After the sync the timeline has the cut on **V1**, a hidden track for each camera, and the sound on tracks of its own.

## Cut

Every camera shows its picture at the playhead, without sound, and the one on screen is outlined. Click a camera, or press its number from **1** to **9**, to cut to it:

- The new camera runs from the playhead to the next cut.
- With the playhead on a cut, the whole shot after it changes and no cut is added.
- A camera that stops early is used as far as it goes. One with no picture at the playhead is refused.
- The sound does not change.

It works while the video plays, so you can cut live: press play, then press numbers. Each cut is an edit made by hand, saved at once and taken back with [undo](timeline-and-transcript.md#timeline). The number keys work while the **Cameras** tab is open and you are not typing in a field.

A switched shot takes the framing of its camera's track, and the grade that camera has elsewhere on the video. It never takes the grade of the shot it replaces.

## What you see

- The pictures come from the files' preview copies.
- Four play at once: the camera on screen and the first of the others. The rest move on once a second, which spares your computer.
- At most nine cameras are shown.
- After a dialogue cleanup the cameras stay in step with the cut, as every camera's track is cut in the same places.
