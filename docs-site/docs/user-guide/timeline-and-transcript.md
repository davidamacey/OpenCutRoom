# Timeline, transcript and inspector

## Timeline

The timeline has video, caption and audio tracks. Pick a tool, then drag:

- **Select:** move clips and trim their edges.
- **Ripple:** trim an edge and move everything after it.
- **Roll:** move a cut between two clips.
- **Slip:** show other footage in the same place.
- **Slide:** move a clip between its neighbours.

Click anywhere in the timeline to move the playhead there, as in Final Cut: on the ruler, on an empty part of a
track, or below the tracks; drag there to scrub. A click on empty space also clears the selection, a click on a gap
selects the gap, and a click on a clip selects it and puts the playhead where you clicked. Dragging a clip or its
edge leaves the playhead where it was.

The preview shows the result as you drag. Split, delete, snap and zoom from the toolbar. Undo and redo step through
the project's version history.

The player plays a preview the engine renders a few seconds at a time, just ahead of the playhead. Where none is
ready yet, the monitor shows a still of the cut at the playhead, and while playback waits for the engine it says
**Rendering the preview** in the corner. With a GPU in the server a stretch renders much faster than it plays.

An edit made while the cut plays doesn't stop it. When the edit is away from what is on screen (a blade at the
playhead, a trim further on), playback goes on and only the changed stretches are rendered again. An edit to the
seconds now playing, or one made while paused, starts the preview again from the playhead. Stretches that didn't
change come from the engine's cache.

On a wide screen the editor fills the window and each panel scrolls on its own. Drag the bar above the timeline, or
focus it and press Up or Down, to give the timeline more or less room.

What you do yourself is saved straight to the timeline. It starts no chat and asks for no review: undo takes it back.
Work as fast as you like: an edit made while the one before it is still saving shows at once and is saved after it,
in order, each its own undo step. If one can't be saved, a message says why.

Each track header has these controls. On a phone they are behind the header's one button, beside the track's name:

- **Lock:** a locked track's clips can't be edited, and edits that would change them are refused.
- **Solo, mute and hide.**
- **Mix:** a level from silent to +24 dB, and pan.

Lock, solo, mute and hide are the track's settings, not edits: undo and redo leave them as they are.

Picture and sound can be linked, so they move, split and trim together:

- **Ctrl+L**, or the clip's right-click menu, links or unlinks them. With **Linked** on in the toolbar, a click selects
  a clip with the clips linked to it; once unlinked, a click selects only the clip you click.
- Hold **Alt** while dragging to move only one side.
- **Sound apart** in the toolbar places new footage as a picture clip plus its linked sound on an audio track.
- **Detach sound** in the clip menu splits a clip you have already placed.

| Key                  | Action                                                    |
| -------------------- | --------------------------------------------------------- |
| Space                | play or pause                                             |
| J, K, L              | shuttle back, stop, forward                               |
| Left, Right          | step                                                      |
| Home, End            | go to the start or end                                    |
| V, B, N, Y, U        | tools: select, ripple, roll, slip, slide                  |
| C, Ctrl+K            | split at the playhead                                     |
| [, ]                 | trim the start or end to the playhead                     |
| Q, W                 | ripple trim the start or end to the playhead              |
| I, O                 | mark in and out                                           |
| X                    | clear the marks                                           |
| M                    | add a marker at the playhead                              |
| Shift+M              | go to the next marker                                     |
| Ctrl+Shift+M         | go to the previous marker                                 |
| ,                    | insert the source at the playhead, pushing the rest later |
| .                    | overwrite at the playhead                                 |
| E                    | append the source to the end of its track                 |
| Delete               | delete, leaving a gap                                     |
| Shift+Delete         | delete and close the gap                                  |
| Ctrl+L               | link or unlink the selected clips                         |
| S                    | snapping on or off                                        |
| +, -                 | zoom                                                      |
| Ctrl+Z, Ctrl+Shift+Z | undo, redo                                                |
| ?                    | all keys                                                  |

On macOS, use Command in place of Ctrl.

Click a file in **Media** to open it in the source monitor, over the player. While it is open, Space, J, K, L, the
arrows, Home and End play and step the source file instead of the cut. I and O mark the stretch you want at the
frame showing; then Insert (**,**), Overwrite (**.**) or Append (**E**) put it on the timeline, at the playhead or the
timeline's in mark. The playhead then moves to the end of what you placed, so the next shot follows it.

The keys work wherever the focus is, except in a text field, a dialog or a menu. With the focus in the media bin or
the review, Delete and Enter act there and not on the timeline.

## Markers

Press **M** to add a note marker at the playhead. Press it again on a marker to open the list. **Markers** in the toolbar opens the same list: it adds a note, to-do or chapter marker at the playhead, and lets you rename, retype or remove the ones there are.

**Shift+M** goes to the next marker and **Ctrl+Shift+M** to the previous one. You can also press a marker on the ruler. With snapping on, clips snap to markers as you drag them. Chapter markers become chapters in an [exported file](exports.md#download-a-file).

## Transcript

The **Transcript** tab shows the words of the cut or of one media file. Click a word to go there, search the text, or select words and choose **Cut** to remove them from the video. Word times need [transcription](../integrations/suite.md#opentranscribe). With none set up, **Transcribe** is off and links to **Settings**.

Where two tracks speak at once, each track's words are kept together under its name. **Cut** removes the time of the
chosen words from every track, as it does elsewhere.

## Clip inspector

Select a clip and open the **Clip** tab. It covers sound (volume, level keys, fades, mute, loudness, ducking under speech), picture (position, size, opacity, speed, reverse, freeze frame, effects and looks), transitions and caption style.

In the **Captions** tab, the background and the spoken word colour each have an opacity, set as a percentage like a clip's opacity.

### Effects

Under **Clean-up and sound effects**, switch on what a clip needs: voice clean-up, noise, click and sibilance removal, an equaliser with any number of bands, high-pass and low-pass filters, a compressor, an expander, a limiter, reverb and pan. Loudness targets, for one clip or the whole video, also take a true peak and a loudness range.

The expander turns down sound under its **Threshold**, such as room noise between words, by at most its **Range**. **Ratio** sets how steeply, **Attack** how fast it opens when sound returns, and **Release** how fast it closes again.

Under **Colour and picture effects** are colour correction (exposure, brightness, contrast, saturation, gamma, warmth and tint), blur, sharpen, vignette, grain, noise reduction, area blur and pixelate, **Key out a colour** (green screen) and **Steady the picture**. A clip the assistant gave a brightness, contrast or saturation effect of its own also shows that effect's **Level**.

### Effect settings over time

These settings can change over a clip:

- Colour correction: **Brightness**, **Contrast**, **Saturation** and **Gamma**
- Vignette: **Amount**
- The **Level** of a brightness, contrast or saturation effect

The other settings, such as exposure, warmth or a blur's radius, hold one value for the whole clip. So do the effects of a track or of the whole video.

A setting that can change has a diamond button under it, between a previous-key and a next-key button. Move the playhead over the clip and choose the diamond to add a key with the value shown; choose it again to take that key off. The field shows the value at the playhead. Once a setting has a key, changing its value adds or changes the key at the playhead. Before the first key the setting holds the first key's value, after the last the last's, and between two it follows the first key's curve.

The key list under the setting changes a key's curve, moves it to the playhead, or removes it. Keys show as small diamonds on the clip in the timeline, above the opacity keys, one for each moment that has any. Switching an effect off removes its keys. The Final Cut, Premiere and OTIO files carry neither effects nor their keys.

For a saturation fade to black and white: turn on **Colour correction**, put the playhead at the start and key **Saturation** at 1, then move to where the colour should be gone and set it to 0.

### Opacity over time

In the **Picture** section, under **Opacity, blend and fades**, move the playhead over the clip and choose **Add an opacity key here**. A key holds a share of the clip's opacity: 100% leaves it as set, 0% hides the clip. Between two keys the opacity follows the first key's curve.

In the key list you can change a key's curve, move it to the playhead, or remove it. Keys show as small diamonds on the clip in the timeline. The Final Cut and Premiere files carry opacity keys; other editors play an OTIO file's clip at one opacity.

## Mixes

A mix is a version of the cut with its own shape, such as vertical or square. The bar above the timeline makes one from the main cut, opens it and says so, and switches between them. Edits and exports apply to the open mix.
