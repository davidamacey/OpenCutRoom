# Your first project

This walks through one edit, from footage to film. It needs an installed OpenCutRoom and, for the assistant, one [AI provider](../ai-providers/overview.md).

In a hurry? The **Make a video** box on **Projects** takes a sentence and your footage and does steps 1 to 3 for you: see [make a video from a sentence](../user-guide/make-a-video.md).

## 1. Sign in and create a project

The web app asks for the password from your `.env`. The desktop app opens without one.

On **Projects**, choose **New project** and give it a name. To try the editor without footage of your own, choose **Sample project** instead. With a photo and video library connected, you can also [start from an album](../integrations/suite.md#openprocessor).

## 2. Add footage

In the **Media** panel, add files in one of two ways:

- pick files that are already on the server, from the media folder you set. They are imported where they lie, and the media folder is read-only.
- upload video, audio or pictures from your computer.

Wait until each file is ready.

A new project opens with an empty timeline: one video track (V1) and one audio track (A1). To place a file by hand,
drag it from **Media** onto a track, or open it in the source monitor and press **Append** (**E**).

## 3. Ask for an edit

Open the **Assistant** tab and describe what you want, for example "cut the dead air and start with the birthday cake". Type `/` to pick a skill, such as `/family-film`. Or open **Quick edits** and press a button.

## 4. Review

The change appears in the **Review** tab under **Needs review**. Play **Before** and **After**, then choose **Keep**, **Revise** (say what should change) or **Reject**.

## 5. Export

Choose **Export** to render an MP4, download captions or make a Final Cut handoff. See [exports](../user-guide/exports.md).
