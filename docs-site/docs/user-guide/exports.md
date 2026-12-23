# Exports

Choose **Export** at the top of a project. An export uses the current version of the cut.

## Film (MP4)

The film is kept on the server.

Choose **Compressed**, **High** or **Original quality**, then **Export film**. The file goes into the films folder, named after the project and the date, with a small JSON file beside it that records its sources.

Tick **Send to OpenProcessor** to add the film to your [library](../integrations/suite.md#openprocessor). Keep the films folder separate from your photo folders.

In the web app the films folder is `films` inside your data folder. You can change it in **Settings**.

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

Each caption track downloads as SRT or VTT.

## Final Cut handoff

**Create folder** writes a folder into the exports folder with the timeline and copies of its footage, plus timeline files for DaVinci Resolve and Premiere Pro. **Include processed audio** adds the processed sound.

The timeline file points at the media by absolute path. If Final Cut runs on a Mac that sees the folder under another path, set both under **Final Cut path map** in **Settings**: the path **On this server** and the path **On the Mac**.
