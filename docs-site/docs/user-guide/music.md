# Music

With [OpenProcessor](../integrations/suite.md) set up, the assistant can use the music of your library: the starter
tracks that come with it and the ones you added there. Without it, add a music file to the project yourself, or use
`/find-music`; everything else on this page about beats still works.

## Asking for music

Ask the assistant for music, for example "add something calm under this". It can:

- list the library's tracks with their length, tempo, mood and licence, with a memory's suggested track first;
- copy the track it chose into the project's media. Copying places nothing on the timeline;
- read the track's beats once it is in the project, and place it in a change you review: keep it, revise it or reject it.

The assistant can also [make new music](generating.md#music-and-sound-effects) when you ask for it.

Beats come from the editing engine, not from the library, so they are there for any music file in the project.

## A memory keeps its song

Importing a memory that has a song copies the song too and puts it, in the proposal, on a track named Music: from the
same place in the song, at the same level and with the same fades. A licence that asks for a line adds it to the closing
card, or makes a card for it.

When the song cannot come along (the library no longer has it, or it asks for a credit and names no artist) the memory
is imported without it and the job says why. A song shorter than the film ends early; it is not looped. The library dips
its music under a clip's own sound when it renders a memory; here, use **Music under speech** for that.

## Licences

The licence of a copied track is kept with the file in the project, together with the line it asks for on the closing
card. The assistant sees both with every request.

| Licence in the library | Closing card |
| --- | --- |
| CC BY (and other CC BY kinds) | `Music: <title> by <artist>, <licence>`. A track that names no artist is refused. |
| CC0, public domain, your own | nothing is asked for |
| anything else | the same line as CC BY, when the track names an artist: check the terms yourself |

The library keeps a longer attribution text for some tracks but does not hand it out, so the line is made from the title
and artist. Where the licence asks for a particular wording or a link, write it on the card yourself.

## Under speech

**Music under speech** (`/music-under-speech`) dips the song while someone talks. When you move paragraphs in the
[transcript](editing-by-transcript.md), sound on a track named Music stays where it is.
