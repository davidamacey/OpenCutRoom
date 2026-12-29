# Suite integrations

OpenCutRoom can use other self-hosted apps. Each is optional: without them the editor still opens, cuts and exports, and each feature that needs one says why it is off.

| Service | What it adds | Without it |
| --- | --- | --- |
| [OpenProcessor](#openprocessor) | projects from albums, memories, moment search and named people; finished films into the library | you add footage from the media folder |
| [OpenTranscribe engine](#opentranscribe-engine) | transcripts with word times, speakers, sound clean-up and separation | see below |
| [Hearth](#hearth) | image, video and sound generation | no generation |
| [OpenSpeakers](#openspeakers) | voices and narration | no narration |

## Setting them up

In Docker, `./setup-opencutroom.sh` shows what is running and asks before it joins anything. It only reads other projects' containers: it never starts, stops or changes one. With `--yes`, or with nobody to ask, it joins only what you name:

```bash
./setup-opencutroom.sh --openprocessor auto --openspeakers auto --audio-engine shared
```

| Option | Takes |
| --- | --- |
| `--openprocessor` | `auto` (the only one running), a container name, an address, or `none` |
| `--openspeakers` | the same four |
| `--audio-engine` | `shared`, `own` or `none` |

You can also set an address and key in **Settings**, or first values in `.env` (see [environment variables](../configuration/environment-variables.md#suite-services)). What you save in Settings wins. The server holds the keys; the browser never gets them.

## What works now

Each card in **Settings** says **Ready**, **Partly ready**, **Off** or **Not set up**, with one sentence that says what to do, and lists every ability with why it is missing. `./opencutroom.sh health` prints the same from a terminal. An answer is kept for a minute, so a service that comes back is picked up without a restart.

**Test** checks what is typed before you save it, and saves nothing. A saved key is sent only to the address it was saved with, so type the key again to test a new address, and again when you save one: saving a new address without it removes the saved key.

An address on this computer or your own network is always reached directly. For one on the internet, OpenCutRoom uses the standard proxy variables when they are set: see [behind a web proxy](../configuration/environment-variables.md#behind-a-web-proxy).

## Model licences

The AI models run in these services, not in OpenCutRoom, and each has a licence of its own. Some are not open source, and
some allow no commercial use. The app shows them where you choose: on the **Generate** page and the Hearth card for
pictures, video and sound, and in the **Narrate** dialog for voices. **Settings > About** and
[About and licences](../about.md#ai-models) list the models known today, with links and credits.

- **Hearth** states a licence for each model, and marks those that are for home use only.
- **OpenSpeakers** states one for each voice model. The app warns when it is non-commercial or for research, such as
  F5-TTS (CC-BY-NC) and Fish Audio (**Built with Fish Audio**).
- **The OpenTranscribe engine** lists its models with their licences: `./opencutroom.sh engine-models --list` for an
  engine of our own. Parakeet and pyannote are under CC BY 4.0 and are credited in the app.
- **OpenProcessor** finds faces with InsightFace's models, which are for non-commercial research only.

The app shows what a service states; the publisher's licence is what counts.

## OpenProcessor

[OpenProcessor](https://github.com/davidamacey/OpenProcessor) is the photo and video library. With it you can start a project from an album, a memory, a search for a moment or a named person, open a project from a library link, and send finished films back. Version 0.7.0 or newer is needed.

Setup joins the network OpenProcessor's API is on (`docker-compose.openprocessor.yml`), or takes an address. It asks for the keys without showing them and keeps each in a file in the data folder's `secrets/`, readable only by the app's user.

| Key | Scopes | Used for |
| --- | --- | --- |
| read key (a person's API key) | `library.read`, `curation.read`; `curation.write` to send films | browsing, searching, people, pulling, films |
| write key (optional) | `curation.read`, `library.write`, `curation.write` | only what a button press writes to the library; without it nothing writes |

| Ability | Needs |
| --- | --- |
| Library | `library.read` |
| People and memories | `curation.read` |
| Finished films into the library | `curation.write` on the read key |
| Writing to the library | the write key |
| The assistant's music: `list_music`, `add_music` | `library.read` |
| Pictures of search results in the assistant's chat | `library.read`, `curation.read` |

The assistant can take [music](../user-guide/music.md) from the library: `list_music` shows the tracks with their tempo,
mood and licence, and `add_music` copies one into the project with its licence and credit line. It places nothing; the
song goes on the timeline in a change you review.

A model that takes pictures also sees one sheet of thumbnails with what `find_moments` finds, drawn from the library's
own thumbnails and storyboards, so nothing is copied to choose. With OpenProcessor 0.8.0 or newer, a photo or video in
which faces or plates are to be blurred or covered, or may have to be, is never on a sheet, neither here nor among the
project's own files; it is named in words instead. The same goes for a file that came from the library while the library
cannot be asked. This holds for the sheets: the editing engine's own frame tools read the project's files as they are,
so do not copy in what no model may see.

For films to be picked up, register the films folder as a source in OpenProcessor.

What comes across is limited: place names, never coordinates, and only people somebody has named and not hidden. You see those names on the page; the assistant's model gets only [the confirmed ones](../user-guide/editing-with-the-assistant.md#what-the-assistant-knows-about-your-files). What the assistant knows about library media comes from OpenProcessor; without it, videos are still measured by the editing engine. Only the items you pick are copied. A short line about each of them also goes with [every request](../user-guide/editing-with-the-assistant.md#what-the-assistant-knows-about-your-files) to the assistant's model.

## OpenTranscribe engine

[OpenTranscribe](https://github.com/attevon-llc/OpenTranscribe)'s engine gives transcripts with a time for every word, which cutting by text and captions use. It also finds who speaks, and cleans up and separates a clip's sound.

You do not need it for transcripts. Without an engine, the editing engine transcribes with [whisper.cpp](https://github.com/ggml-org/whisper.cpp), which is built into the image and runs on the processor. The first transcript downloads its models from Hugging Face, about 1 GB in all: Whisper large-v3-turbo (574 MB), one that times each word (378 MB) and two that tell speakers apart (46 MB). Your footage is not sent anywhere. Sound clean-up, separation and sound facts need the engine.

Speakers are found once over the whole recording, so one person keeps one name through a long file. Without the engine, the editing engine finds them itself.

Sound clean-up and separation read the sound from a folder that the engine and OpenCutRoom both mount (`docker-compose.audio.yml`). Setup chooses one of three:

### A shared engine

For an engine that several apps use, running on this computer on its shared network (`ot-engine-shared`, or `CUTROOM_ENGINE_NETWORK`):

```bash
./setup-opencutroom.sh --audio-engine shared
```

OpenCutRoom joins as the client `opencutroom`, with its own secret and its own scratch folder. Setup takes the secret file the engine's operator gave you (`SETUP_ENGINE_SECRET_FILE`, or it asks), or makes a new one and prints the `[[auth.clients]]` stanza for the operator to add. The secret is never printed, and the engine's internal secret is never used.

A named client uses the engine's gRPC address and the shared folder for everything, transcripts too: the folder has to work from both sides.

### Our own engine

One engine beside the app (`docker-compose.engine.yml`), on a network of the two with no way out to the internet, with no published port, a read-only root and no added rights. It is offered when `ENGINE_IMAGE` names an engine image on this computer: build or load one first; setup pulls none.

```bash
ENGINE_IMAGE=<your engine image> ./setup-opencutroom.sh --audio-engine own
./opencutroom.sh engine-models
```

It needs the image, about 10 GB of disk for its models, and a graphics card with 8 GB of memory or more, or the CPU, which is much slower. Setup asks which card (`SETUP_ENGINE_GPU` with `--yes`). To leave room on it for other programs, set `OT_ENGINE__GPU__VRAM_BUDGET_MB` in `.env` to the most memory the engine may use, in MiB; models that do not fit together then take turns. The models folder (`./engine-models`, or `CUTROOM_ENGINE_MODELS_DIR`) is outside the data folder, so backups leave it out and a restore does not replace it.

`./opencutroom.sh engine-models` installs models:

| Command | Does |
| --- | --- |
| `engine-models --list` | every model set with its size, what it does, its licence and whether it is installed |
| `engine-models` | installs what transcripts with word times, speakers, sound events and noise removal need, and prepares again what a newer engine no longer takes as installed, after asking |
| `engine-models <set or capability>...` | installs what is named, for example `noise_removal` |
| `--yes` | downloads without asking; it accepts no licence |
| `--accept-licence <token>` | accepts exactly that licence, as `--list` prints it; the engine records who accepted it |

A set with a licence to accept, or whose use is restricted (non-commercial, research only, custom terms), is installed only when you name it. After you put a newer engine in `ENGINE_IMAGE`, run `./opencutroom.sh engine-models` again: the new engine may not load a set as the old one left it, and the command prepares it again, also one you once installed by name. One whose licence has not been accepted still waits for its name. The command also makes the models ready for the card, or for the CPU: run it again after moving the engine from one to the other. Run `./opencutroom.sh restart` afterwards.

Separation takes a SAM Audio model, whose licence you accept, and the encoder of its prompts, which comes with it: name the model, for example `sam-audio-small` (6 GB, and 2.4 GB more for its converted copy). Its converted copy is made by the engine. Engine builds from before 28 December 2026 cannot make it: separation stays off there, and the card in Settings says so.

#### Models you already have

Point setup at a [Hugging Face cache](https://huggingface.co/docs/huggingface_hub/guides/manage-cache) (the `HF_HOME` folder or its `hub/`) that holds models already downloaded. Setup asks for it, or takes it from its environment:

```bash
CUTROOM_ENGINE_DOWNLOADED_DIR=/path/to/huggingface ENGINE_IMAGE=<your engine image> \
  ./setup-opencutroom.sh --audio-engine own
```

`engine-models` then copies each file it needs from there, and downloads only what is missing or is not exactly the version the engine uses. The engine checks every copy. The folder is only read, and is not needed once the models are installed: they are copies, so they take their space again. A licence still has to be accepted.

A models folder that another engine of the same version has filled can be used as it is: name it in `CUTROOM_ENGINE_MODELS_DIR`. Two engines should not install into one folder at the same time.

### No engine

`--audio-engine none` takes the engine out. Sound features stay off.

### What the engine can do

| Ability | Used for |
| --- | --- |
| Words, word times | transcripts, cutting by text, captions |
| Speakers | who is speaking |
| Noise removal | **Clean** on a clip's sound |
| Voice and music separation | **Separate** on a clip's sound |
| Loudness, sound events, noise level, pace and pauses | the assistant's `sound_facts` and [editing cues](../user-guide/editing-cues.md) |
| Stretches of sound | `sound_facts` looking for a sound you describe, such as applause |
| Emotion | editing cues and `sound_facts`, only when **Include emotion** is on |

The assistant gets these as text: laughter, loud moments, long pauses, raised or faster voices, and a sound you describe
in files it names. Scores are hints, and no model is given the sound.

What an engine can name depends on its version and its models. The engine this was tried with (contract 1.25, December
2026) names laughter and applause among other sounds. To look for a sound you describe it needs a model for that
(`engine-models sound_spans`), and emotion needs one of its own (`engine-models emotion`). Emotions are angry, happy and
sad.

Which of these work depends on the engine's version and the models installed. One that does not work says why: its model is not installed, its licence is not accepted yet, it could not be loaded, it does not fit on the card, or it is installed but the engine does not use it yet. When the engine is busy, the app waits for up to 30 minutes. When the card runs out of memory or fails during the work, the work is tried five times at most and then fails with that reason. A file the engine cannot use, such as a protected one, fails at once. Voice and music separation needs a model with a licence of its own (SAM Audio), so it is off until you accept it. An engine can also be given by address in Settings, with its internal secret. Until the engine first answers, the editing engine keeps its own transcription, and the app asks again by itself, at least every five minutes. Once it is in use, a transcription started while it does not answer fails and says so: whisper.cpp does not take over, so that a file's words are not silently of lower quality. Clearing the address stops sound being sent there and goes back to whisper.cpp.

## Hearth

Hearth is the gateway to the image, video and sound models. It powers [generation](../user-guide/generating.md). Which models exist is read from it. Pictures are made only at Hearth's own gateway addresses (`http://hearth-gateway:8000`, or port 8032 on this computer); at another address only video and sound are ready.

Music and sound effects come from OpenSoundRoom, an app of its own that Hearth passes requests to. Nothing is set here for it: when Hearth lists its models, the Hearth card shows **Music and sound effects** as ready. Without it the card can still say **Ready**, and names what is missing.

### Free music and sounds

OpenSoundRoom also searches Openverse and Freesound for [free music and sounds](../user-guide/music.md#free-music-and-sounds) and fetches what you add. The accounts are entered in OpenSoundRoom's own settings, never here:

- **Openverse** works without an account for about 10 searches a day. A registered client, which asks for a contact address, allows far more.
- **Freesound** needs a key of your own, free for non-commercial use of its API.

A library that is switched off there or lacks its key is sent nothing, and the panel says why. Search words go from OpenSoundRoom to the library. To play a result, OpenCutRoom fetches it from the file servers of Freesound, Jamendo or Wikimedia over HTTPS. It uses the `HTTPS_PROXY` of its environment when there is one, and sends neither its own name nor yours.

## OpenSpeakers

Narration uses [OpenSpeakers](https://github.com/attevon-llc/OpenSpeakers). When it runs on this computer, setup finds it and asks before it joins its network (`docker-compose.openspeakers.yml`):

```bash
./setup-opencutroom.sh --openspeakers auto
```

It also takes a container's name, an address such as `http://voices.example:8080`, or `none`. Or give the address on the **OpenSpeakers** card in Settings; the Narrate dialog and the assistant's voice tools work once it answers and has a voice ready. OpenSpeakers has no keys of its own, so leave the key empty unless something in front of it asks for one (`SETUP_OPENSPEAKERS_KEY` gives it to setup).

The voices are its models', each under its own [licence](#model-licences). Only clone a voice when the person has agreed.

## One network for all of them

If the services share one Docker network, name it in `CUTROOM_SUITE_NETWORK`; setup then offers `docker-compose.suite.yml`. Services can also be reached by any address the container can reach.

## Drafting a memory and sending footage

Both happen only when you start them from the page: **Draft it in the library** in the
[Make a video box](../user-guide/make-a-video.md#writing-to-the-library) and **Send to the library** in the editor's
**Media** panel. They need the OpenProcessor write key, and the read key needs
`curation.read`.

Sending footage also needs `CUTROOM_OP_FILMS_DIR`, a folder that OpenProcessor has registered as a source. Footage it
cannot already read is copied to `films/sent/` there; keep that folder.
