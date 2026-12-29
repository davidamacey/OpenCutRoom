---
title: Architecture
hide_table_of_contents: true
---

import Diagram from '@site/src/components/Diagram';

One Rust service, `cutroom`, is the only thing you connect to. It handles the sign-in, serves the Svelte interface, starts and watches the [Scarlet](https://github.com/Forward-Future/scarlet) engine and its assistant host, passes engine requests through, and does the work that is new here: suite connections, generation and exports.

<Diagram
  name="architecture"
  alt="The browser or the desktop window connects to cutroom, the Rust service, on port 5673. cutroom keeps settings and jobs in PostgreSQL or a SQLite file, and starts two Node programs: the Scarlet engine and the assistant host. These three run in one container or in the desktop app. The engine reads and writes your folders. The assistant host edits through the engine, calls cutroom's tools, and asks the model you choose: a local model on your own hardware, or a cloud model, which gets transcripts and frames. cutroom can also use four optional services: OpenProcessor, Hearth, the OpenTranscribe engine and OpenSpeakers."
/>

Green is OpenCutRoom's own, blue is Scarlet's, and sand is what is yours. Dashed grey lines are optional. **The red line is the assistant's way off your computer:** with a cloud model, what the assistant reads and looks at goes to that provider. With a [local model](../ai-providers/overview.md) it goes to your own.

- **Scarlet's engine** holds projects, versions, change review, transcripts and rendering. OpenCutRoom builds it from a pinned release with [our patches](https://github.com/davidamacey/OpenCutRoom/tree/main/engine/patches) and never keeps a second copy of its data. It listens only inside the container, and the browser never gets its token.
- **The assistant host** is Scarlet's too. It runs Claude Code, whichever model you choose. Its tools come from **`cutroom-mcp`**, Scarlet's tool server with a few more, so the assistant can also generate and search the library.
- **The database** holds only what is `cutroom`'s own: settings, keys, sessions, jobs and takes. It is PostgreSQL, in a container of its own, in a new Docker install, and SQLite in the desktop app and in older installs ([the database](../operations/database.md)).
- **Your folders** are the footage, which is mounted read-only, and the data folder with projects, exports and films.
- **The optional services** are other self-hosted apps: [OpenProcessor](../integrations/suite.md#openprocessor) for the photo and video library, [Hearth](../integrations/suite.md#hearth) for generation, the [OpenTranscribe engine](../integrations/suite.md#opentranscribe-engine) for speech and sound, and [OpenSpeakers](../integrations/suite.md#openspeakers) for voices. Without them, transcription still works: the engine has it built in.

## How an edit happens

<Diagram
  name="flow"
  alt="Your footage, whose files stay as they are, becomes a transcript with a time for every word. From there you either edit by hand, in the words or on the timeline, or write a request: a sentence or a script. The assistant turns a request into a list of changes. You review each one before and after, and keep it or ask for a revision. Both ways end in an export: an MP4 or a timeline for another editor."
/>

Both ways work on the same timeline, and you can mix them: ask for a rough cut, then finish it by hand. See [editing by transcript](../user-guide/editing-by-transcript.md), [editing with the assistant](../user-guide/editing-with-the-assistant.md) and [exports](../user-guide/exports.md).

The design and its reasons are in [`docs/design/00_plan.md`](https://github.com/davidamacey/OpenCutRoom/blob/main/docs/design/00_plan.md).
