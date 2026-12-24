# Exports

Choose **Export** at the top of a project. An export uses the current version of the [mix](timeline-and-transcript.md#mixes) open in the editor, which the page names under its title. To export another mix, open it in the editor first.

## Film (MP4)

The film is kept on the server.

Choose **Compressed**, **High** or **Original quality**, then **Export film**. The file goes into the films folder, named after the project and the date, with a small JSON file beside it that records its sources.

A long film may take as long as it needs, as long as it keeps moving. The export is stopped, with the reason on the page, when the render's progress has not advanced for 30 minutes (time waiting behind the engine's other renders does not count), or after 48 hours in all.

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

OTIO carries reversed clips, a speed ramp at its average speed, and opacity keys (in its metadata: OpenCutRoom reads them back, other apps play the clip at one opacity). Importing Final Cut or Premiere XML is not supported.

## Final Cut handoff

**Create folder** writes a folder into the exports folder with the timeline and copies of its footage, plus timeline files for DaVinci Resolve and Premiere Pro. **Include processed audio** adds the processed sound. The timeline files are titled after the open mix.

The timeline file points at the media by absolute path. If Final Cut runs on a Mac that sees the folder under another path, set both under **Final Cut path map** in **Settings**: the path **On this server** and the path **On the Mac**.
