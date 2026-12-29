# Introduction

OpenCutRoom is a self-hosted video editor you can talk to. You describe an edit, or run a skill, and an assistant makes it on your timeline. Every change it makes waits for you: play it beside the original, then keep it, send it back with a note, or reject it. You can also do everything by hand.

It runs two ways from one codebase: a [web app in Docker](../installation/install.md) on a machine at home, and a [desktop app](../installation/desktop.md).

The editing engine is [Scarlet](https://github.com/Forward-Future/scarlet), built from a pinned release. OpenCutRoom adds the interface, the sign-in, the connections to other self-hosted apps, generation and the exports.

It is not a replacement for Final Cut Pro or DaVinci Resolve: there is no colour grading suite, node compositing or plugins. When a cut needs finishing, [hand it off](../user-guide/exports.md).

OpenCutRoom is in development. The [releases](https://github.com/davidamacey/OpenCutRoom/releases) have a Docker image; Linux desktop packages come with some releases.

![The editor: media, player, transcript and timeline](/img/screenshots/editor.jpg)

![A proposed change in Review, playing its After side](/img/screenshots/review.jpg)

Footage: *Tears of Steel*, (C) Blender Foundation | mango.blender.org, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

## Where to go next

- [Quick start](quick-start.md)
- [Install it](../installation/requirements.md)
- [Make your first project](first-project.md)
- [Edit with the assistant](../user-guide/editing-with-the-assistant.md)
