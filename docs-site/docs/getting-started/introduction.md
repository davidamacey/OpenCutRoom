# Introduction

OpenCutRoom is a self-hosted video editor you can talk to. You describe an edit, or run a skill, and an assistant makes it on your timeline. Every change it makes waits for you: play it beside the original, then keep it, send it back with a note, or reject it. You can also do everything by hand.

It runs two ways from one codebase: a [web app in Docker](../installation/install.md) on a machine at home, and a [desktop app](../installation/desktop.md).

The editing engine is [Scarlet](https://github.com/Forward-Future/scarlet), built from a pinned release. OpenCutRoom adds the interface, the sign-in, the connections to other self-hosted apps, generation and the exports.

It is not a replacement for Final Cut Pro or DaVinci Resolve: there is no node compositing and there are no plugins. When a cut needs finishing, [hand it off](../user-guide/exports.md).

OpenCutRoom is in development. The [releases](https://github.com/davidamacey/OpenCutRoom/releases) have a Docker image; Linux desktop packages come with some releases.

![The editor: media, player, transcript and timeline](/img/screenshots/editor.jpg)

![A proposed change in Review, playing its After side](/img/screenshots/review.jpg)

Footage: *Tears of Steel*, (C) Blender Foundation | mango.blender.org, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

## What is in it

- [Timeline, transcript and inspector](../user-guide/timeline-and-transcript.md), with [compound clips](../user-guide/timeline-and-transcript.md#compound-clips) and [adjustment clips](../user-guide/timeline-and-transcript.md#adjustment-clips)
- [Editing by transcript](../user-guide/editing-by-transcript.md): transcription is built in, and the [OpenTranscribe engine](../integrations/suite.md#opentranscribe-engine) adds sound clean-up, separation and sound facts
- [Colour grading](../user-guide/colour.md), [keyframes](../user-guide/keyframes.md), [titles](../user-guide/titles.md) and [cutting between cameras](../user-guide/multicam.md)
- [AI masks](../user-guide/masks.md), off until you have a mask service, which does not ship with OpenCutRoom
- [Generation](../user-guide/generating.md), [music](../user-guide/music.md) and [narration](../user-guide/narration.md)
- [Exports](../user-guide/exports.md), and [the database](../operations/database.md) behind a Docker install

## Where to go next

- [Quick start](quick-start.md)
- [Install it](../installation/requirements.md)
- [Make your first project](first-project.md)
- [Edit with the assistant](../user-guide/editing-with-the-assistant.md)
