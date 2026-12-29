# Timeline, transcript and inspector

## Timeline

A new project gets an empty timeline when you open it. If the engine could not make one, the panel says so: choose
**Try again**.

The timeline has video, caption and audio tracks. Pick a tool, then use it on a clip:

- **Select (V or A):** move clips and trim their edges.
- **Blade (B):** click a clip to split it there, with its linked sound. Hold **Alt** to split only the side you click.
- **Ripple (T):** trim an edge and move everything after it.
- **Roll (Shift+T):** move a cut between two clips.
- **Slip (Y):** show other footage in the same place.
- **Slide (U):** move a clip between its neighbours.

The keys follow Final Cut Pro where it has one: **T** is its Trim tool, which ripples. It has no key of its own for
roll, so that is **Shift+T**.

### Two-up view while trimming

While you drag with **Ripple**, **Roll**, **Slip** or **Slide**, the player shows two frames side by side, and they
follow the pointer:

| Dragging             | Left                             | Right                            |
| -------------------- | -------------------------------- | -------------------------------- |
| Ripple or Roll, edge | Last frame out, before the cut   | First frame in, after it         |
| Slip, the clip       | The clip's new first frame       | The clip's new last frame        |
| Slide, the clip      | Last frame of the clip before it | First frame of the clip after it |

The frames come straight from the source files, without effects, transforms or the layers above. A side says "no
clip" where nothing meets that edge. A plain trim with **Select** shows no two-up view.

The mouse works as in Final Cut:

- **Click** an empty part of a track, or below the tracks, to move the playhead there and clear the selection.
- **Drag** from empty space to draw a box that selects the clips it covers. Hold **Shift** or **Ctrl** to add them to
  the selection. Locked tracks are left out.
- **Drag along the ruler** to scrub.
- Turn **Skim** on (**S**) to have the playhead follow the mouse over the timeline with no button held.

A click on a gap selects the gap, and a click on a clip selects it and puts the playhead where you clicked. Dragging
a clip or its edge leaves the playhead where it was.

The preview shows the result as you drag, and the clip stays under the pointer when the timeline scrolls. Split, delete, snap, skim and zoom from the toolbar; **Fit** (**Shift+Z**)
shows the whole cut. Undo and redo step through the project's version history.
On a phone the toolbar is one row: swipe it sideways for the rest.

**Up** and **Down** move the playhead to the previous and next edit point, where a picture or sound clip starts or
ends. **X** marks the range of the clip under the playhead (the selected one, else the top picture), and **Alt+X**
clears the marks. **F** (or **Shift+F**, Final Cut's Reveal in Browser) is match frame: it opens that clip's file in
the source monitor at the frame under the playhead.

## Replace and fit to fill

Open a file in the source monitor and mark it with **I** and **O** if you want only part of it. Then select a clip and
choose **Replace** or **Fit to fill** in the toolbar, or in the clip's right-click menu. Both keep the clip's place,
length and effects, replace the linked sound of the same recording with it, and are one undo step.

- **Replace** plays the new file from its in mark at the clip's speed. The out mark is not used. A file too short for
  the clip is refused.
- **Fit to fill** changes the speed so that the whole marked stretch plays in the clip's time, and takes off a speed
  ramp or freeze frame. It also fills a selected gap, or a marked range, when no clip is selected. A speed outside
  0.1x to 32x is refused.

## Split at shot changes

Right-click a video clip and choose **Split at shot changes**. The engine reads the picture in the stretch the clip
plays and the clip is split, with its linked sound, at every place the picture changes, on the first frame of the new
shot. It is one edit, so one undo joins the pieces again. A long recording takes a while to read the first time.

## Adjustment clips

An adjustment clip has colour, effects and a position but no picture. It changes everything under it, as one picture, for
as long as it lasts: one clip can grade a whole scene or push in on it, B-roll included, instead of every shot having
its own copy. It works like an adjustment clip in Final Cut Pro or Resolve, or an adjustment layer in Premiere.

1. Mark a range with **I** and **O**, or select the clips to cover. With neither, the new clip covers five seconds from
   the playhead.
2. Choose **Adjustment** in the toolbar. The clip goes on a video track above every picture playing then (a new one
   when none is free) and ends no later than the last picture.
3. It is selected, so the **Clip** tab shows its **Picture** settings: position and crop, strength and blend, colour
   and picture effects, a LUT, a grade and a mask. Nothing changes in the video until you set one.

Then treat it like any other clip: move it, trim it, split it, copy its grade, switch it off or delete it, and undo each
step.

- **What it covers:** the video tracks below its own. Captions and the tracks above it are left as they are, so a title
  above it is neither graded nor moved. The clip names what it does on the timeline.
- **Position and crop** place everything under it anew as one picture, with keyframes to move it, for example a slow push
  in over three shots. Where the picture no longer reaches, the video's background shows. It enlarges the finished
  picture, so for a close-up of footage larger than the video, set the size on that clip itself: it stays sharper.
- **Mask** limits the clip to a line, circle or rectangle. Outside it the pictures are left as they are. Mask keys move
  it, for example to follow a face with a blur.
- **Blend** mixes the changed picture with the unchanged one. On its own it blends the picture with itself: **Screen**
  brightens it, **Multiply** darkens it.
- **Strength** is how much of all this shows, and can move over the clip with keys, for example to fade a look in. The
  [settings that can change over a clip](#effect-settings-over-time) can be keyed here too.
- **Cutting under it:** when you delete a stretch and close it up, the clip gets shorter with the video and stays over
  the same pictures. A split, a trim to the playhead or **X** acts on the picture under the playhead, not on an
  adjustment clip above it, unless you select it first.
- **What it can't do:** key out a colour, steady the picture, use an AI mask or change sound. Those need the recording
  itself. A window in its grade stays still: move the clip's own mask instead. To mirror the picture, ask
  the assistant: there is no control for it here.
- **In the player:** the preview shows it, drawn by the engine like the rest of the cut. Blur looks as it will in the
  export; sharpen, grain and noise reduction are drawn on the small preview picture and look stronger there, so check
  them on an exported still or film.
- **In other editors:** the Final Cut, Premiere, OTIO and EDL files leave it out: see [exports](exports.md#other-editors).

The assistant can add and change adjustment clips too: ask it for one look over a scene, or a slow push in
over several shots.

## Compound clips

A compound clip is several clips made into one, with a small timeline of its own inside: Final Cut's compound clip,
Premiere's nested sequence. The video looks and sounds the same after you make one, and the whole scene then moves,
trims, changes speed and takes a grade, a mask or a transition as one clip.

1. Select the clips and choose **Compound** in the toolbar or **Make a compound clip** in the clip menu (**Alt+G**).
2. To change what is inside, double-click it, or select it and choose **Open** (**Alt+Down**). The timeline and the
   player show the inside. The bar above the tracks names it, and is where you rename it.
3. Choose **Back** (**Alt+Up**) or **Whole video** in that bar to return, to the same moment.
4. **Take apart** (**Ctrl+Shift+G**) puts the clips back on the timeline.

Each of these edits is one undo step, also the ones you make inside.

- **Waveform:** the clip shows what is heard inside it, the loudest sound at each moment.
- **Copies:** splitting a compound clip leaves two clips that play the same inside. An edit inside changes both, and the
  bar says how many clips it changes.
- **Length:** the clip keeps its length when the inside gets longer or shorter. Trim its end out to show more; past the
  end of what is inside it shows nothing.
- **One inside another:** three deep at most. A compound clip can't hold itself.
- **Where it can't be made**, a message says why: a caption is selected, a track is locked or on solo, a picture you left
  out lies between the ones you chose, or a transition joins a chosen clip to one you left out.
- **Taking one apart** drops what you set on the compound clip itself, such as its opacity, effects or fades, and a
  message names it. One that plays backwards, holds a frame or has a speed ramp can't be taken apart until it plays at
  one speed again.
- **What is only for the whole video:** captions, the video's loudness, and changes the engine or the assistant works out
  (ducking, J and L cuts, restoring cut words, matching colour). While a compound clip is open, they ask you to go back
  to the whole video. **Chat**, **Quick edits** and **Review** always work on the whole video.
- **What needs one recording:** AI masks, takes, smooth slow motion, **Clean the sound**, **Fit music** and **Replace**
  don't work on a compound clip. All but **Replace** need a clip of the whole video, so to use them on a clip inside,
  take the compound clip apart first.
- **Its look:** an adjustment clip or a blend mode inside reaches what is under the compound clip until you change the
  compound clip's own picture (size, opacity, effects, speed, a mask or a transition). From then on it reaches only what
  is inside.
- **In other editors:** the files hold the clips inside instead: see [exports](exports.md#other-editors).

The **Transcript** tab finds words said inside a compound clip and cuts them from the video like any others. The
assistant can make, open and take apart compound clips too.

## Cutting to music

Right-click a music clip on a sound track and choose **Show beats**. The engine measures the file, and its beats show
as ticks under the ruler wherever the timeline plays that file, following each clip's trim and speed. The first beat of
a bar has a taller tick. A file whose tempo is unclear shows no beats, and the reason. A very long file (over 20 minutes) is read only for the stretch the clip plays. **Hide beats**
takes them off.

With snapping on (**N**), clips, trims, drops and the blade also snap to beats. A clip edge, the playhead or a marker
wins over a beat at the same distance. A clip you drag does not snap to its own beats.

## Monitors and timecode

Times show as timecode, **HH:MM:SS:FF** (hours, minutes, seconds, frames). At 29.97 and 59.94 frames a second it is
drop-frame, written with a `;` before the frames, as in the exported EDL.

To go to a time, press the timecode under the player, or **Ctrl+P** or **=**, type it and press **Enter**. Digits fill
from the frames up, as in Final Cut: `1:00` or `100` is one second, `1000` is ten seconds, `1:02:03:00` is an hour,
two minutes and three seconds. Start with **+** or **-** to move from the playhead: `+10` is ten frames on, `-1:00`
one second back. **Esc** leaves the playhead where it was.

On a window 1600 pixels wide or more, the source monitor sits to the left of the player. Press either monitor to give
it the keys (it gets a blue outline); pressing the timeline gives them back to the player. On a narrower window the
source monitor lies over the player until you close it.

The player plays a preview the engine renders a few seconds at a time, just ahead of the playhead. Where none is
ready yet, the monitor shows a still of the cut at the playhead, and while playback waits for the engine it says
**Rendering the preview** in the corner. With a GPU in the server a stretch renders much faster than it plays.

An edit made while the cut plays doesn't stop it. When the edit is away from what is on screen (a blade at the
playhead, a trim further on), playback goes on and only the changed stretches are rendered again. An edit to the
seconds now playing, or one made while paused, starts the preview again from the playhead. Stretches that didn't
change come from the engine's cache. See also [preview copies](#preview-copies).

On a wide screen the editor fills the window and each panel scrolls on its own. Drag the bar above the timeline, or
focus it and press Up or Down, to give the timeline more or less room.

What you do yourself is saved straight to the timeline. It starts no chat and asks for no review: undo takes it back.
Work as fast as you like: an edit made while the one before it is still saving shows at once and is saved after it,
in order, each its own undo step. If one can't be saved, a message says why. If you close or reload the tab while an
edit is still saving, the browser asks first.

An edit made at a place in time (ripple delete, closing a gap, a split, a trim, a move, a placed file, a marker, a
speed change) is also dropped, with a message, when an edit before it was not saved and the clips are no longer where
they were when you made it: at those times it would now change other footage. Choose again and repeat it. Edits that
only name clips, such as Delete, are still saved.

Each track header has these controls. On a phone they are behind the header's one button, beside the track's name:

- **Lock:** a locked track's clips can't be edited, and edits that would change them are refused.
- **Solo, mute and hide.**
- **Mix:** a level from silent to +24 dB, and pan.

Lock, solo, mute and hide are the track's settings, not edits: undo and redo leave them as they are.

Picture and sound can be linked, so they move, split and trim together:

- **Ctrl+L**, or the clip's right-click menu, links or unlinks them. With **Linked** on in the toolbar, a click selects
  a clip with the clips linked to it; once unlinked, a click selects only the clip you click.
- Hold **Alt** while dragging to move only one side.
- **Sound apart** in the toolbar places new footage as a picture clip plus its linked sound on an audio track: the
  first unlocked one with nothing in the way, else a new one. Insert moves later sound along, so only a clip playing
  across the insert point is in its way.
- **Detach sound** in the clip menu splits a clip you have already placed.

| Keys                          | Action                                                       |
| ----------------------------- | ------------------------------------------------------------ |
| Space                         | Play or pause                                                |
| J                             | Play backwards, faster each press                            |
| K                             | Stop                                                         |
| L                             | Play forwards, faster each press                             |
| Left                          | Back one frame                                               |
| Right                         | Forward one frame                                            |
| Shift+Left                    | Back one second                                              |
| Shift+Right                   | Forward one second                                           |
| Home                          | Go to the start                                              |
| End                           | Go to the end                                                |
| V, A                          | Select: move clips, trim edges                               |
| B                             | Blade: click a clip to split it                              |
| T                             | Ripple: trim an edge and move what follows                   |
| Shift+T                       | Roll: move a cut, nothing else moves                         |
| Y                             | Slip: show other footage in place                            |
| U                             | Slide: move a clip between its neighbours                    |
| Ctrl+B, C, Ctrl+K             | Split at the playhead                                        |
| Delete, Backspace             | Delete, leaving the gap                                      |
| Shift+Delete, Shift+Backspace | Delete and close up                                          |
| [                             | Trim the start to the playhead                               |
| ]                             | Trim the end to the playhead                                 |
| Q                             | Ripple trim the start to the playhead                        |
| W                             | Ripple trim the end to the playhead                          |
| Ctrl+L                        | Link or unlink the selected clips                            |
| Alt+G                         | Make a compound clip of the selected clips                   |
| Ctrl+Shift+G                  | Take the selected compound clip apart                        |
| Alt+Down                      | Open the selected compound clip                              |
| Alt+Up                        | Go back out of a compound clip                               |
| Ctrl+Z                        | Undo                                                         |
| Ctrl+Shift+Z, Ctrl+Y          | Redo                                                         |
| Esc                           | Cancel a drag, else clear the selection                      |
| Up, ;                         | Go to the previous edit point                                |
| Down, '                       | Go to the next edit point                                    |
| Ctrl+P, =                     | Type a timecode, or + or - to move by that much              |
| Shift+M                       | Go to the next marker                                        |
| Ctrl+Shift+M                  | Go to the previous marker                                    |
| I                             | Mark in (on the source while it has the keys)                |
| O                             | Mark out (on the source while it has the keys)               |
| X                             | Mark the range of the clip under the playhead                |
| Alt+X                         | Clear the marks                                              |
| F, Shift+F                    | Match frame: open the source at the frame under the playhead |
| ,                             | Insert the source at the playhead, pushing the rest later    |
| .                             | Overwrite at the playhead                                    |
| E                             | Append the source to the end of its track                    |
| M                             | Add a marker at the playhead; on a marker, open the list     |
| S                             | Skimming on or off: the playhead follows the mouse           |
| N                             | Snapping on or off                                           |
| Shift+Z                       | Fit the timeline to the window                               |
| +                             | Zoom in                                                      |
| -                             | Zoom out                                                     |
| ?                             | Show the keyboard shortcuts                                  |
| Alt+V                         | Dictate to the assistant, while held                         |

On macOS, use Command in place of Ctrl and Option in place of Alt. Press **?** in the editor for the same list.

That list is also where you change keys. Choose **Change** beside a command, then press its new key (Esc keeps the old one). A key another command already has is refused, and the message names it; Esc, Tab, Enter and the numbers 1 to 9 stay with the page, and your browser keeps a few combinations such as Ctrl+W for itself. **Reset** puts one command back and **Reset all** every one. The **Keys** menu takes the keys of Final Cut Pro or DaVinci Resolve where the editor has the same command, following [Apple's list](https://support.apple.com/guide/final-cut-pro/keyboard-shortcuts-ver90ba5929/mac) and [Blackmagic's](https://documents.blackmagicdesign.com/UserManuals/DaVinci-Resolve-15-Keyboard-Shortcuts.pdf). Changed keys are kept in this browser only.

Click a file in **Media** to open it in the source monitor. While it has the keys, Space, J, K, L, Left, Right,
Home and End play and step the source file instead of the cut. I and O mark the stretch you want at the frame showing
(**X** marks the whole file); then Insert (**,**), Overwrite (**.**) or Append (**E**) put it on the timeline, at the
playhead or the timeline's in mark. The playhead then moves to the end of what you placed, so the next shot follows it.

The keys work wherever the focus is, except in a text field, a dialog or a menu. With the focus in the media bin, the
review or another panel beside the player, Delete, Enter, Up and Down act there and not on the timeline.

### Preview copies

The engine makes a small copy of each video in the background and previews from that; exports always use the
original. With a GPU encoder it copies every video. Without one, the web app copies the videos that are taller than the
preview (540 lines unless changed), one at a time, at the lowest priority, so playback and exports go first. A video that
already has its copy is not copied again, and no copy starts while the data disk is nearly full.

Without a GPU, a minute of 1080p took 1.5 minutes of processor time and a minute of 4K about 4 minutes, spread over a few
cores, on our busy test server. A long 4K recording can take hours on a small machine; you can edit meanwhile. The copies
took about 6 MB a minute, more for footage with a lot of movement. To turn this off, set `SCARLET_SOFTWARE_PROXIES=0`
in `.env` and run `./opencutroom.sh restart`.

## Import captions

**Import SRT** in the toolbar puts a subtitle file's captions on the caption track. If the track has captions already,
choose **Replace** or **Add**. Blocks with no times, no text or an end before their start are skipped, and a message
says how many; the number line above the times may be missing. One file can bring up to 5,000 captions.

## Markers

Press **M** to add a note marker at the playhead. Press it again on a marker to open the list. **Markers** in the toolbar opens the same list: it adds a note, to-do or chapter marker at the playhead, and lets you rename, retype or remove the ones there are.

**Shift+M** goes to the next marker and **Ctrl+Shift+M** to the previous one. You can also press a marker on the ruler. With snapping on, clips snap to markers as you drag them. Chapter markers become chapters in an [exported file](exports.md#download-a-file).

## Transcript

The **Transcript** tab shows the words of the cut or of one media file. Click a word to go there, search the text, or select words and choose **Cut** to remove them from the video. Every file with sound is transcribed as you add it, by the transcriber built into the app or by the [OpenTranscribe engine](../integrations/suite.md#opentranscribe-engine) when one is set up. The first transcript downloads the built-in transcriber's models, about 1 GB. A build with no transcriber leaves **Transcribe** off, with a link to **Settings**. A transcription under way still shows as **Transcribing** after you reload the page.

### Transcribe again

To redo a file's words, for example after setting up the OpenTranscribe engine, choose the file in **Words of** and
choose **Transcribe again**. The words you have stay until the new ones are complete, and also if it fails. Your cuts
and other timeline edits stay as they are, as do captions already on the timeline. Spellings the assistant corrected
are applied to the new words where they match.

You can also put the video in another order by moving its paragraphs: see [editing by transcript](editing-by-transcript.md).

Where two tracks speak at once, each track's words are kept together under its name. **Cut** removes the time of the
chosen words from every track, as it does elsewhere.

A cut is an edit like any other: the words leave the video at once, and it is saved after the edits before it, as its
own undo step. If it can't be saved, a message says why. Because a cut takes out a stretch of time, it is also dropped,
with a message, when an edit before it was not saved and the chosen words are no longer where you chose them.

To put cut words back, choose the recording in **Words of**: the words the video leaves out are struck through. Select
them and choose **Restore**. They return where they were cut, on every track that was cut there, and later clips move
along. Choose part of a cut and only those words come back. Words cut off the start or the end of the video
can be restored too. **Restore** appears once a chosen word is struck through.

It can't put words back where the video does not go on to the same recording at the same speed, where another clip lies
across the cut, or where another track would have to play more than its file holds, such as music that starts at its first
second together with the video. A message says so, and nothing changes.

## Review

The **Review** tab, beside **Clip**, lists the assistant's changes. Its tab shows how many wait for you. See
[editing with the assistant](editing-with-the-assistant.md#review-every-change).

## Clip inspector

Select a clip and open the **Clip** tab. Position, crop, mask, opacity and effect settings can move over a clip: see [keyframes and curves](keyframes.md). The tab covers sound (volume, level keys, fades, mute, loudness, ducking under speech), picture (position, size, opacity, speed, reverse, freeze frame, effects and looks), transitions and caption style.

Speed, reverse and freeze frame change every clip you have selected, as one undo step, as Final Cut's Retime does
(its guide: [change clip speed](https://support.apple.com/guide/final-cut-pro/change-clip-speed-ver40b00150/mac),
[reverse clips](https://support.apple.com/guide/final-cut-pro/reverse-or-rewind-clips-ver15f879b3/mac)). Other
stills and graphics in the selection are left as they are, since
[speed can't be changed on them](https://support.apple.com/guide/final-cut-pro/intro-to-retiming-clips-ver15f86b6a/mac).
Speed ramps change only the clip shown and its linked clips that are selected with it.

### Smooth slow motion

A video slowed down repeats its pictures: 30 a second at a quarter of the speed leaves 7.5 different ones. For a video
clip slower than its file, **Make the slow motion smooth**, under **Speed**, draws the missing pictures in between and
proposes the smooth copy in the **Review** tab. **Keep** puts it in the cut.

- Only the part the clip plays is copied, with what its transitions show. The clip keeps its speed, ramp, length, sound
  and keyframes, and the original file is not touched.
- A clip can be at most 60 seconds long as it plays (with a ramp: at its slowest speed). Split a longer one first.
- It is slow work for the processor: a few pictures a second at most in HD, and about four times longer in 4K. One clip
  is made at a time. You can go on editing; **Cancel** stops it and removes what it had made.
- If you trim, retime or replace the clip meanwhile, nothing is proposed, and the copy stays in the media bin.
- The pictures in between are estimated from the motion. Fast movement, things passing in front of each other and
  water or leaves can wobble. Footage filmed at a high frame rate looks better, and is refused when it already has a
  picture for every frame.
- The copy is 8-bit. HDR footage has fewer shades in it. Camera Log and see-through video are refused.

### What moves when you retime

Later clips on the retimed tracks move to fit. With **Linked** on, a click selects a picture and its linked sound, so
both change together. To change one side alone, hold **Alt** as you click it, or turn **Linked** off. If that makes it
shorter and the other side keeps the linked clips after it from moving up, a gap is left. A linked pair is never pulled
apart or laid over another clip: where one of its tracks can move further than the other, both stop or go where the
other needs them.

In the **Captions** tab, the background and the spoken word colour each have an opacity, set as a percentage like a clip's opacity.

**Mute** keeps the clip's level: switch it off and the level is back. The page remembers it until you reload; after
that, an unmuted clip plays at 0 dB and a message says so.

### Effects

Under **Clean-up and sound effects**, switch on what a clip needs: voice clean-up, noise, click and sibilance removal, an equaliser with any number of bands, high-pass and low-pass filters, a compressor, an expander, a limiter, reverb and pan. Loudness targets, for one clip or the whole video, also take a true peak and a loudness range.

The expander turns down sound under its **Threshold**, such as room noise between words, by at most its **Range**. **Ratio** sets how steeply, **Attack** how fast it opens when sound returns, and **Release** how fast it closes again.

Under **Colour and picture effects** are colour correction (exposure, brightness, contrast, saturation, gamma, warmth and tint), blur, sharpen, vignette, grain, noise reduction, area blur and pixelate, **Key out a colour** (green screen) and **Steady the picture**.

In the viewer, a blur, area blur or pixelate is drawn on the clip's smaller preview copy, scaled to look the same as in the export, so blurred clips play smoothly. The export always draws it on the original. Sharpen, grain, noise reduction and steadying need the original picture, so a clip with one of them previews from the original and can play more slowly.

A clip the assistant gave a brightness, contrast or saturation effect of its own also shows that effect's **Level**.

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

A mix is a version of the cut with its own shape, such as vertical or square. The bar above the timeline makes one from the main cut, opens it and says so, and switches between them. Edits and exports apply to the open mix. A mix opens once the edits made before it are saved; an edit made while it opens is dropped, with a message, so it can't land on the wrong mix.
