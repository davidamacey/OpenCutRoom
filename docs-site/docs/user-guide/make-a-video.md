# Make a video from a sentence

The **Make a video** box on **Projects** turns a sentence into a first cut that you review. It needs an
[assistant](../ai-providers/overview.md); a [photo library](../integrations/suite.md#openprocessor) is optional.

## What you choose

| Field | What it does |
| --- | --- |
| What should the video be? | your sentence, up to 500 characters |
| Length | about 30, 60, 90 or 120 seconds, or **Automatic** |
| Shape | 16:9, 9:16, 1:1, 4:5, or as the footage is |
| Music | **Let the assistant choose**, **No music**, or a track of your library with its licence |

## Where the footage comes from

With a library, **Footage** offers three ways:

- **Search**: press **Find picks**. The library reads your sentence as filters (a date, a place, a person) and shows
  each as a chip: press one to remove it, or choose another reading. A library that cannot read sentences searches your
  words as typed.
- **Album**: choose an album, or **All videos**, then **Show picks**.
- **Files**: choose video, picture and sound files from your computer.

The picks are listed best first. Remove any you do not want; **Load more** adds the next ones, up to 500. Nothing is
copied while you choose.

Without a library the box takes files only, and says what a library would add.

## One approval

**Make the video** is the only approval. It then, step by step:

1. creates the project,
2. copies the picks to this server, or adds your files,
3. adds the song, when you chose a track,
4. sends the request to your assistant with the [`/prompt-reel`](editing-with-the-assistant.md) skill.

The assistant is sent your sentence and looks at frames of the footage, as for any request. With a cloud model, those
leave your computer; see [security](../installation/security.md).

Each step shows where it stands. **Cancel** stops the one that is running; the project and what arrived in it are kept.
If something does not arrive, the box names it and offers **Try again** or **Continue with what arrived**. Without an
assistant the project and footage are still made: set one up in Settings and press **Try again**.

You can leave or reload the page. The box remembers the run in this browser and carries on when you come back to
**Projects**; a copy goes on by itself on the server meanwhile. **Start over** and **Start another** clear the box, not
the project. After a reload, files that had not been added yet have to be chosen again.

## What you get

A cut that waits in **Review**: play it, then **Keep**, **Revise** or **Reject** it. The skill measures its own cut with
[the reel check](editing-with-the-assistant.md#the-reel-check) (cuts on the beat, gaps, repeats, words cut in half,
length), fixes what it can and says what it could not check. No model hears the sound of your footage, so listen to it
yourself.

## Writing to the library

These two need the [write key](../integrations/suite.md#openprocessor). Without it they are not shown. Each says what
it sends and where before you press, and sends nothing until you do.

| Button | Where | What is sent |
| --- | --- | --- |
| Draft it in the library | the Make a video box, under the picks | your sentence; the library makes a memory of it |
| Send to the library | the editor's **Media** panel | the project files you tick, which the library keeps and analyses |

A drafted memory is found under **From album** > **Memories**. Sending footage also needs a shared films folder; see
[drafting a memory and sending footage](../integrations/suite.md#drafting-a-memory-and-sending-footage).
