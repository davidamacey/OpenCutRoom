---
title: Media
---

The **Media** panel lists the files of the open project. Press a file to open it in the source monitor, or drag it
onto a track.

## Add files

- **Add** takes a path on the server or a file from this computer.
- **Library** picks from your [OpenProcessor](../integrations/suite.md) library: an album, a search or a memory. The
  originals are copied to the server and join the open project. Picked moments and memories are also proposed on
  the timeline, for you to review. Files that could not be copied are named in a message.
- **Sounds** searches public libraries for [free music and sound effects](music.md#free-music-and-sounds).

## 360° video

A 360° video is marked **360°** in the list and in its details. You choose where a clip of it looks, and the clip
becomes an ordinary picture.

### What is recognised

The file must be all of these:

- a stitched, flat (equirectangular) picture of the whole sphere, not stereo 3D
- an `.mp4` file with one video stream, exactly twice as wide as it is high, and not rotated
- tagged as 360° in its own metadata

Camera originals (such as `.insv` or `.360`) are not stitched, and a wide picture without the tag is an ordinary
video. Open the recording in the camera maker's program, export it as a full 360° video (not a reframed one) to MP4
with its 360° metadata kept, and add that file.

### Set the view

Select the clip, open the **Clip** tab, then **Picture**, then **360° view**:

| Setting | What it does |
| --- | --- |
| **Left and right** | Turns the camera. Above 0 is to the right. |
| **Up and down** | Above 0 looks up. |
| **Tilt** | Rolls the horizon. |
| **Field of view** | How wide the camera sees, from 1 to 170 degrees. A clip starts at 90. |

The picture in the player changes once the setting is saved. **Add a view key here** makes the view
[move over the clip](keyframes.md). **Show the flat panorama** takes the view off, keys and all. You can also
[ask the assistant](editing-with-the-assistant.md#360-footage).

A video added by an earlier version may not carry the mark. **360° view** is still offered for an `.mp4` that is
twice as wide as it is high: setting a view reads the file again, and a file without the tag is refused with a
message.

The preview is drawn from the original file, so large recordings can play slowly until that stretch has been rendered.

## Folders

Choose a folder above the list to see only what is in it, with the folders inside it. The plus button makes a folder;
inside a folder it makes one within it. A file's **Details** button moves it to a folder. An empty folder can be
removed. Folders organise the project only; no file moves on disk.

## Set aside and restore

**Set aside** in a file's details takes it out of the project's list. It stays on disk. Open the line below the list
and press **Restore** to bring it back. While the app is still reading or transcribing a file, it cannot be set
aside: try again when that finishes.

## Ratings and keywords

A file's **Details** button sets a rating of 1 to 5 and keywords, separated by commas, then **Save**. The same
dialog shows what is known of the file: caption, people, place, date, objects and speech. These come from the library
or from a measurement, and are shown as they are.

## Search, filter and sort

The search box looks through file names, captions, people, places, objects, speech and keywords. It narrows together
with the folder, kind, rating and keyword filters. Sort by the order added, name, date taken, length or rating.
