# Colour grading

You can grade a clip by hand: select it, open the **Clip** tab, then **Picture**, then **Colour grade**. Nothing is
baked into your media files. A grade is a setting on the clip, undone from the timeline's history like any other edit.

The editor's engine draws every picture. While you move a control, a still of the frame under the playhead appears at
the top of the panel with your change on it; letting go saves the change. Move the playhead over the clip first: off
the clip there is no still.

## Corrections

- **Primaries:** exposure in stops, warmth, tint, contrast, saturation, **Protect shadows** (fades the correction out
  toward black) and **Strength** (how much of the whole correction is applied).
- **Wheels** (lift, gamma, gain, offset) and **Tonal wheels** (shadows, midtones, highlights): drag the puck toward a
  colour, or focus it and use the arrow keys (Shift for small steps). The **level** raises or lowers all three
  channels, and each channel can be typed.
- **Curves:** one for all channels and one each for red, green and blue. Press the plot to add a point and drag it.
  A focused point takes the arrow keys; Delete removes it.
- **Hue bands:** turn, saturate or brighten one range of hues, up to 24 bands.

A clip can carry several corrections, applied one after another: **Add a correction** starts the next one, **Reset
this correction** removes the one shown, and **This correction is on** switches it off without losing it. Grades the
assistant makes (such as a colour match) open here too, and stay exactly as they are until you change something.

## Grade part of the picture

- **Colour selection** limits a correction to a hue, a saturation range or a brightness range, or to everything else.
- **Window** limits it to an ellipse or a rectangle, with a soft edge, inside or outside. A window is placed on the
  camera's picture, so it stays on the same content when the clip is trimmed or moved.

**Show what is selected (not saved)** turns the still black and white: white is where the correction applies. It is
only a view; the film is not changed.

### Track a window

Put the playhead where the subject is, place the window on it, and press **Track with the assistant**. The assistant
follows the subject through the shot and the result comes back as a change to
[review](editing-with-the-assistant.md): keep it, revise it or reject it. **Stop tracking, keep this box** turns a
tracked window back into a still one. Tracking needs an assistant to be set up
([AI providers](../ai-providers/overview.md)).

## Scopes

Press **Scopes** under the player to see the frame under the playhead as measurements:

- **Waveform:** brightness, left to right as in the picture, black at the bottom and white at the top.
- **Parade:** the same for red, green and blue side by side. Levels that differ on something neutral show a colour cast.
- **Vectorscope:** which hues are in the frame and how strong they are. The centre is grey.
- **Histogram:** how much of the frame has each level, for red, green and blue.

A scope is drawn from the finished frame, with every grade, effect and caption, in the values of the picture you see.
It is asked for a moment after the playhead or the cut stops changing, and never while the cut plays: the one on
screen stays until you pause. At most two are drawn at once; if one cannot be drawn, press **Retry**.

## Copy, paste and stills

- **Copy grade** takes all of a clip's corrections. **Paste grade** replaces the grade of every selected picture clip
  with them; their other effects stay.
- Under **Stills**, **Keep a still of this frame** saves the graded frame with its grade. **Compare** shows it under
  the current frame, **Apply** puts its grade on the selected clips.

Stills are kept in this browser, per project, up to 12; another computer or browser does not see them, and clearing
the browser's data removes them.
