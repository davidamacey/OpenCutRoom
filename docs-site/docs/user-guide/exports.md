# Exports

Choose **Export** at the top of a project. An export uses the current version of the [mix](timeline-and-transcript.md#mixes) open in the editor, which the page names under its title. Films can be made of [several mixes at once](#several-mixes); for the other files, open the mix in the editor first.

## For a platform

Choose **YouTube**, **Shorts**, **Reels** or **TikTok**, then **Set up the mix**. A mix of the platform's shape is opened (made from the main cut if there is none), its size is set, and its loudness target is set to the platform's. The loudness is saved as an edit of yours, so **Undo** in the editor takes it back. The films and files below are then made from that mix.

| Platform | Shape | Size      | Loudness | Shape and size from                                                                     |
| -------- | ----- | --------- | -------- | --------------------------------------------------------------------------------------- |
| YouTube  | 16:9  | 1920x1080 | -14 LUFS | [Video resolution and aspect ratios](https://support.google.com/youtube/answer/6375112) |
| Shorts   | 9:16  | 1080x1920 | -14 LUFS | [Three-minute Shorts](https://support.google.com/youtube/answer/15424877)               |
| Reels    | 9:16  | 1080x1920 | -14 LUFS | [Reels resolution and size](https://help.instagram.com/1038071743007909)                |
| TikTok   | 9:16  | 1080x1920 | -14 LUFS | [Video ad specifications](https://ads.tiktok.com/help/article/video-ads-specifications) |

The platforms' pages give the shape, and some only a smallest size; 1080p is used for all four. None of them publishes a loudness target: -14 LUFS is the figure usual for online video. Platforms change these, so check the page when it matters.

## Loudness

An export carries the sound as the mix has it. Nothing levels it by itself: a mix can come out quieter than online video usually is, or with peaks over full scale that clip.

Tick **Level the whole video for online video (-14 LUFS)** to change that for the open mix. The engine then measures the whole video, applies one gain to reach -14 LUFS and limits true peaks to -1.5 dBTP; where a video has tall peaks, the limiter can leave it about 1 LU short of the target. Films and downloaded videos and sound of that mix all carry it. Untick to export the sound untouched.

The tick is the video's loudness target under Sound in the Clip panel, saved as an edit of yours, so **Undo** takes it back; another figure can be set there. With [several mixes](#several-mixes), each has its own: open a mix to set it. The EDL, OTIO and Final Cut timeline files do not apply it.

## Film (MP4)

The film is kept on the server.

Choose **Compressed**, **High** or **Original quality**, then **Export film**. The file goes into the films folder, named after the project and the date (and the mix, unless it is Main), with a small JSON file beside it that records its sources.

### Several mixes

When the project has more than one mix, tick the ones to make a film of (up to 20) and choose **Export films**. Each film is a job of its own, with its own progress and **Cancel**; one that fails leaves the others. A mix with nothing saved yet can't be ticked. If the queue is full, the page names the mixes that were not queued.

Each film is drawn with its own mix's cut, size and frame rate, whichever mix is open in the editor. If a mix's settings change while its film is being asked for, that film fails with a message to export it again, and nothing is saved for it.

### The check of a finished film

When a film is written, the engine reads the file and the job says what it found. A warning is shown when the file's length, frame count, picture size, frame rate or sound format is not the mix's, when its loudness or true peak misses the mix's target, when it has stretches of black, or when it could not be measured. Stretches that hold still are noted without a warning, since stills and freeze frames do. The film is kept whatever the check finds. Cancelling while the file is being checked also keeps the film.

A long film may take as long as it needs, as long as it keeps moving. The export is stopped, with the reason on the page, when the render's progress has not advanced for 30 minutes (time waiting behind the engine's other renders does not count), or after 48 hours in all. Once every section is drawn, the engine finishes the sound and joins the film without reporting progress (the bar waits near 87%), so that last step has 2 hours.

**Send to OpenProcessor** adds the film to your [library](../integrations/suite.md#openprocessor). It is ticked when films can be sent. It can't be ticked until OpenProcessor's address and key are set in **Settings** and the server has `CUTROOM_OP_PROJECT` and `CUTROOM_OP_FILMS_DIR`. Keep the films folder separate from your photo folders.

In the web app the films folder is `films` inside your data folder. You can change it in **Settings**.

An export that is stopped abruptly, for example by a restart, can leave an unfinished `.film-*.part` file in the films folder. When the next film export starts, it removes the ones that have not changed for an hour.

## Download a file

The engine makes a file of the cut and you download it in the browser. Choose a **Preset**:

| Preset                                        | File                       |
| --------------------------------------------- | -------------------------- |
| Video to share, Small draft, Original quality | H.264 MP4                  |
| H.265, AV1                                    | MP4                        |
| ProRes 422, ProRes 422 HQ, DNxHR              | MOV                        |
| Animated GIF                                  | GIF, without sound         |
| PNG images                                    | a TAR of numbered pictures |
| Sound only                                    | WAV or M4A                 |

**Advanced** shows the settings the preset's format takes: height, frames a second, a constant quality (CRF) or an average bitrate, leaving the captions off the picture, and a range. Leave a field blank to let the engine decide. **From** and **To** start at the timeline's marks (**I** and **O**) when you open the page from the editor.

Chapter markers on the timeline become chapters in the file. **Earlier exports** lists finished files you can download again. If you leave the page while one is being made, it carries on and appears there when done.

## Still picture

**Save still** downloads one frame as a PNG at the video's own size. The time starts at the editor's playhead.

## Captions

Each caption track downloads as SRT or VTT. With **From** or **To** set under [Download a file](#download-a-file), the captions cover the same stretch as that video, and their times count from its start. A track with nothing in the stretch says so instead. Hidden and empty tracks are not listed.

## Other editors

**EDL** downloads an edit decision list (CMX 3600) and **OTIO** an OpenTimelineIO file of the open mix. Neither holds the footage. Both are titled after the open mix, and for a mix other than the main one the download's name includes it too.

**Import OTIO** (here, or in the editor under **Media**, **Add**) reads a timeline edited elsewhere. It arrives as a change under **Needs review**, so you see it before and after and then keep or reject it. The footage it names must already be in the project; if some is missing, the page lists it.

OTIO carries reversed clips, a speed ramp at its average speed, and opacity keys (in its metadata: OpenCutRoom reads them back, other apps play the clip at one opacity).

Neither format can say an [adjustment clip](timeline-and-transcript.md#adjustment-clips), so both leave it out and the
pictures under it play as if it were not there. The page says how many are left out, the EDL notes it at its top, and the Final
Cut handoff lists each one with what it does in the folder's read-me. When you import an OTIO file or a Final Cut XML, the
adjustment clips of the open mix are laid over the same pictures again.

No file for another editor holds a [compound clip](timeline-and-transcript.md#compound-clips) as one. EDL, OTIO and the
Final Cut handoff hold the clips inside it, where they play, without what you set on the compound clip itself. One that
plays backwards, holds a frame or has a speed ramp is left out whole. This page lists each with what it loses, and so do
the EDL's notes and the handoff's read-me. Video, audio and stills show it as you see it. In an HDR export, a compound
clip whose picture you changed is drawn in standard range.

These files do not carry an [AI mask](masks.md) either: a clip cut out by one shows its whole picture and covers what is under it, and one whose effects it limited has them on the whole picture. The Final Cut handoff names each such clip in the folder's read-me. A film has the mask drawn in.

Nor do they carry a [360° view](editing-with-the-assistant.md#360-footage): the clip shows the whole flat panorama there, and the handoff names it in the read-me. A film shows the view.

### Import Final Cut XML

**Import Final Cut XML** (in the same two places) reads a cut back from Final Cut Pro, or from another app that writes FCPXML. In Final Cut, select the project and choose **File**, **Export XML**. Newer versions save a package ending in `.fcpxmld`: on the Mac, right-click it, choose **Show Package Contents** and pick `Info.fcpxml` inside.

The cut arrives as a change under **Needs review**, against the open mix. The footage must already be in the project, under the file name it has in Final Cut; if some is missing, the page lists it and nothing is changed. If the file holds several projects, the first is read.

| Kept | Read as something simpler | Left out |
| --- | --- | --- |
| Where each clip sits, its trim and its track, connected clips and secondary storylines | Compound, multicam and synchronized clips become their own clips; an audition becomes its chosen clip | Titles and generators |
| Speed, speed ramps, reverse and held frames | Final Cut's push, slide, wipe, fade to color and dissolve become the nearest one here; any other becomes a dissolve | Effects, color correction and audio effects |
| Position, scale, rotation, crop and opacity, with their keyframes | Uneven scaling uses the width; a **Crop** is not enlarged to fill the frame | Ken Burns moves, distortion and stabilization |
| Level, fades and level keyframes; split edits, with the sound on a track of its own | Easing between keys becomes ease in, ease out or both | Pan, muted stretches and separate levels for one clip's channels |
| Captions (their text), markers, chapters and to-dos | Cuts move to the nearest frame when the frame rates differ | Keywords, ratings and roles |

After an import that left out titles, effects or adjustments, the page lists them. Where a clip plays the same part of the same footage as one in the open mix, it keeps that clip's effects, mask, 360° view and caption style, and adjustment clips stay over the pictures they covered, so a trip to Final Cut and back does not lose them.

The older Final Cut Pro 7 XML, which Premiere writes, can't be imported. A file that declares XML entities of its own is refused without being read.

## Final Cut handoff

**Create folder** writes a folder into the exports folder with the timeline and copies of its footage, plus timeline files for DaVinci Resolve and Premiere Pro. **Include processed audio** adds the processed sound. The timeline files are titled after the open mix.

The timeline file points at the media by absolute path. If Final Cut runs on a Mac that sees the folder under another path, set both under **Final Cut path map** in **Settings**: the path **On this server** and the path **On the Mac**.
