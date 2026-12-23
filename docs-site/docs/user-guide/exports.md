# Exports

Choose **Export** at the top of a project. An export uses the current version of the cut.

## Film (MP4)

Choose **Compressed**, **High** or **Original quality**, then **Export film**. The file goes into the films folder, named after the project and the date, with a small JSON file beside it that records its sources.

Tick **Send to OpenProcessor** to add the film to your [library](../integrations/suite.md#openprocessor). Keep the films folder separate from your photo folders.

In the web app the films folder is `films` inside your data folder. You can change it in **Settings**.

## Captions

Each caption track downloads as SRT or VTT.

## Final Cut handoff

**Create folder** writes a folder into the exports folder with the timeline and copies of its footage, plus timeline files for DaVinci Resolve and Premiere Pro. **Include processed audio** adds the processed sound.

The timeline file points at the media by absolute path. If Final Cut runs on a Mac that sees the folder under another path, set both under **Final Cut path map** in **Settings**: the path **On this server** and the path **On the Mac**.
