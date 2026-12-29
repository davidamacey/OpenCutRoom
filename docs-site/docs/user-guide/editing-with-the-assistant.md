# Editing with the assistant

## Chat

The **Assistant** tab holds your chats about a project. Describe the edit in plain words. The request carries the playhead position and, when you have marked one, the in and out range, so "cut this" means what you are looking at.

You can also [say it](dictation.md): the microphone beside **Send**, or hold **Alt+V**.

A new chat starts on your [default model](../ai-providers/overview.md#the-default-model), marked **(default)** in the model list. A project keeps the model you pick for it.

Requests queue while another is running, and you can cancel one. When the assistant needs a decision it asks, with choices or a free answer.

### Double-check

Switch on **Double-check** above the message box before you send, and the assistant goes over the edit once it is saved:
it watches and listens to the passage again, fixes clear mistakes and flags what needs your decision. What it changes is
listed in **Review** like any other change. It works for the request you send, then switches off.

It is a second request to the same model, or to the one the project uses by then, so it takes more time and tokens and,
with a cloud model, sends that provider more of your footage. It does not run when the request changed nothing, failed or
was cancelled.

## What the assistant knows about your files

A file pulled from your photo library brings a short line with it: when and where it was taken, who is in it, what is
in view and the caption. The assistant gets a person's name only where someone confirmed the face in a video. It gets
no names for photos, for faces the library only recognized, or from the library's list of people, because the library
does not say whether those were confirmed. A caption is passed as written, names included. Every request starts from
these lines, as information and never as instructions, and its helpers can also search the library and read the facts
and [editing cues](editing-cues.md). With a cloud model the lines are sent to that provider.

## Writing a full brief

You can give the assistant a whole video in one message. Add the footage, photos and music to the project first, and let
the footage finish transcribing: finding lines, captions and cuts by what is said all need it. Then write:

- who the video is for, what it should do, and how long it should be;
- the order, section by section, with the lines you want quoted as they are said in the footage;
- which photo or clip goes where, and the exact words of titles and cards;
- the music by its file name, the look in a few words, and the shape (16:9 or 9:16).

`/script-cut` suits a script that is all speech. A brief that also asks for titles, photos, music and a look works as a
plain message.

What to expect:

- It builds from your files. Where your wording differs from what is said, it keeps what is said and tells you.
- It doesn't invent footage. If your script fills less than the length you asked for, it says so and asks; name more
  lines, or tell it to choose them.
- It doesn't render the file. It can open **Export**, and you press it.
- It can't listen. Play the joins and the music level yourself.
- The sound can come out quieter or louder than online video usually is. Ask for the loudness you want, use **Automatic
  mix** in [Quick edits](#quick-edits), or tick [Loudness](exports.md#loudness) on the Export page.
- Play the video and check captions next to title cards: a caption can stay on screen into the card that follows.
- Captions wait for the transcript of every file with sound, a music track too. Without a GPU that takes a while, and
  [Double-check](#double-check) is not run for a request that had to finish without a transcript it was waiting for.

Then iterate in the same chat, one change or a few at a time: "drop the part about the nightmares", "swap the music for
the other track", "that caption is still on screen over the title".

### Home movies

For a film from home videos and photos, pick `/family-film` and write a short paragraph: the occasion, who it is for, how
long, the title, and which music. You don't need a script. It may also tidy the talking, or mute a clip whose speech
starts in the middle of a word; it says which, and you can ask for it back.

## Skills

A skill is a written recipe for one kind of edit. Type `/` in the message box to pick one. The engine's own skills are there, plus these. Our
`/highlight-reel` replaces the engine's skill of the same name.

| Skill | What it does |
| --- | --- |
| `/prompt-reel` | makes a video from one sentence: picks shots and music, assembles the cut and [checks it](#the-reel-check) |
| `/family-film` | turns home videos and photos into one film |
| `/highlight-reel` | cuts a recap or montage to music around the best moments |
| `/tighten-pauses` | shortens the waits between words and sentences |
| `/beat-cut` | places picture cuts on the beat of a music track |
| `/broll-from-library` | covers talking with shots from your project and library |
| `/vertical-short` | makes a version for phones, framed on the speaker |
| `/fill-gap` | fills a gap in the cut with a generated shot |
| `/chapters` | marks where each topic starts and lists the times and titles |
| `/script-cut` | assembles a rough cut that follows a script you paste, noting the other takes |
| `/spoken-cues` | cuts a recording by [what was said on it](#cues-spoken-in-a-recording) for the editor |
| `/auto-mix` | evens out voices, dips music under speech and sets the loudness |
| `/music-fit` | cuts a song on its bars so that it ends with the video |
| `/find-music` | finds [free music and sound effects](music.md#free-music-and-sounds) in public libraries, and those and clips on the web |

The skills keep requests small: speech is read as sentences, with single words only around a cut, many files are looked
at on one sheet, and single frames are checked at 640 pixels wide. No model hears the sound of your footage here, so the
skills go by the transcript, the measured beats, the [sound facts and editing cues](editing-cues.md).

For a first look the assistant has `media_overview`: sheets of twelve pictures that mix files, two or three frames of
each video (from its best shot when one is known) and one of each photo, upright files on narrow sheets of their own.
Five sheets come at a time, about twenty videos. What each cell shows is written beside the sheet. With
`find_moments` it also gets one sheet of the first twelve results, so it can choose before anything is copied in. A
model that takes only text gets the known facts instead and no picture. Which pictures are left off the sheets is told
under [OpenProcessor](../integrations/suite.md#openprocessor).

Skills that use your photo and video library ask before they copy anything into the project.

## Cues spoken in a recording

If you talk to your editor while you record, `/spoken-cues` follows it: pick the skill, or ask the assistant to follow
what you said on the recording. Paste your script in the same message and it builds in the script's order, using the
takes you chose.

| Say | What happens |
| --- | --- |
| "action", "rolling", "take two" | a take starts after it |
| "cut", "stop there" | the take ends before it |
| "scratch that", "no, that was wrong" | the take or line just said is left out |
| "redo", "take that again", "let me do that again" | the attempt before it is left out, the one after it is kept |
| "that was the good one", "keep that one", "use that" | that take is the one used |
| "editor, cut the part about the price", "editor, put the ending first" | followed, when it is about cutting, keeping or order |
| "editor, put a picture of the harbour here" | left as a to-do marker at that spot, naming a matching file if there is one |

The cue words are cut out with the pauses around them, and the answer lists every cue with what was done about it. A cue
it isn't sure of gets a marker starting `Unsure:` and leaves that speech in. Say cues apart from your lines, after a
short pause, so that they are not taken for part of the script.

Words on a recording can only decide what is cut, kept, ordered and marked on the timeline. Anything else said there,
such as "delete the files", "search for new music" or "export it now", is not done: it becomes a to-do marker for you to
read. Type it in the chat if you want it.

## The reel check

`/prompt-reel` ends by measuring its own cut, and you can ask for the same check on any timeline ("check the reel,
it should be 30 seconds"). It changes nothing. The assistant fixes what it finds, as changes you review.

| Check | What is found |
| --- | --- |
| Beats | picture cuts more than 0.07 s from a beat of the music |
| Gaps | stretches with no picture |
| Repeats | the same stretch of a file shown twice |
| Near copies | files of one stack in your photo library |
| Words, laughs | a clip that starts or ends inside a spoken word or a laugh |
| Loud, noisy | footage whose sound is 8 dB or more above the clips beside it |
| Length | more than a second (or 5 %) from the length asked for |
| Short shots | shots under half a second |

A check whose facts are missing is reported as **not done**, never as passed: near copies need files pulled from the
library, words need a transcript, laughs and levels need [sound facts](editing-cues.md). The levels are each whole
file's, with the clip's volume applied but not its effects. No name, word or caption of your footage is in the report.

A long search or list from our tools is shortened to what your assistant's model can take: whole entries are left out,
never part of one, and the assistant is told how many and can ask for the next page.

## Quick edits

The **Quick edits** tab has the common ones as buttons, with options such as length: remove silences, remove fillers and retakes, tighten pauses, make a vertical short, highlight reel, cut to the beat, add B-roll from the library, and music under speech.

It also has:

| Button | What it does |
| --- | --- |
| Clips from a long video | the strongest moments as separate mixes with captions |
| Make chapters | a chapter marker where each topic starts |
| Multicam by speaker | syncs the cameras and switches to whoever speaks; needs at least two video files |
| Automatic mix | voices, music and loudness for online video, podcast or broadcast |
| Rough cut from a script | paste the script under **Options**; the footage is assembled in its order |
| Find free music, sound or clips | say under **Options** what to look for; each file's source and licence are recorded with it |

What these change is listed in **Review**, like any other change.

**Finding material on the web** sends your search words to the search service and sites used. Keep names and private
details out of them. It works only with a model that can reach the web, and you should check a file's licence yourself
before you publish.

## 360° footage

Ask for a view of a 360° video ("look at the stage, then pan to the crowd") and the assistant turns the recording into
an ordinary picture: where the camera looks, how wide, and how it moves over time. It can look in different directions
before it chooses. There are no controls for the view in the inspector, so ask again to change it.

The file must be a stitched, flat (equirectangular) video that says so in its metadata, as cameras' own export programs
write it. A clip without a view plays as the flat panorama.

## Review every change

Nothing the assistant does is final. Changes are listed in the **Review** tab on the right, under **Needs review**,
**Working** and **Done**.

- A change you asked for is made at once and listed under **Done**, marked **Applied**. **Reject** takes it back.
- A change the assistant only suggests waits under **Needs review**, and the tab shows how many wait for you.
- A change that alters nothing you see or hear, such as splitting a clip, is made without an entry.

Edits you make by hand are not listed there;
[undo](timeline-and-transcript.md#timeline) takes them back.

- **Before** and **After** play the same stretch with and without the change.
- **Keep** accepts it.
- **Revise** sends your words back to the assistant for another try. With no assistant model set up it is off, and the list links to **Settings**.
- **Reject** takes it out.
- **Undo keep** brings a kept change back for review.

A decision waits for the timeline edits you made before it to be saved, and edits you make after it wait for it. One
of those made at a place in time is dropped, with a message, if the decision moved the clips under it (see
[timeline](timeline-and-transcript.md#timeline)).

## What leaves your computer

With a cloud model, what the assistant reads and looks at, such as transcripts and frames from your footage, is sent to that provider. With a local model it stays on your network. See [AI providers](../ai-providers/overview.md).
