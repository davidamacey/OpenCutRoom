# Editing cues

Editing cues are hints from audio models about a recording: the sounds in it (laughter, applause, a door), how it was
said (faster, louder, a long pause), a sentence in another language and, only if you allow it, a guess at the emotion in
a voice. They help you and the assistant find the moments that matter. They are never rules: a model can be wrong, and
cues carry the model's score where it gives one.

The cues come from two places:

- the **audio engine** of your [suite connections](../configuration/app-settings.md), which hears the recording itself:
  nothing is uploaded elsewhere and no token is needed;
- **OpenTranscribe's library**, for a recording you link to a file there by hand.

The cue lane is **off** until you turn it on.

## Set up

In **Settings → Editing cues**, turn on **Show editing cues**. With an audio engine set up, that is all. To also read
OpenTranscribe's library:

1. In OpenTranscribe, a super-admin creates a service account and issues it a service token with the `media:read`
   scope (OpenTranscribe's "Service tokens" page).
2. In **Settings → Editing cues**, give the OpenTranscribe **backend** address (the
   web app's API, not the transcription engine's address in Suite connections) and paste the token. The token is
   write-only: the page only shows that one is saved, and saving a new address without typing the token again removes
   it.

Leave **Include emotion** off unless you want it. Emotion is a guess about a person: while it is off, the engine is not
asked for it. OpenTranscribe can also hold it back on its side; then it is never shown here, whatever this switch says.

The first values can come from `CUTROOM_TRANSCRIBE_BACKEND_URL` and `CUTROOM_TRANSCRIBE_BACKEND_TOKEN` (or
`CUTROOM_TRANSCRIBE_BACKEND_TOKEN_FILE`); see [environment variables](../configuration/environment-variables.md).

## What the engine hears

The engine listens to a recording once: in the same job that finds its speakers, or the first time the assistant asks
about it. It measures the loudness and, where the engine has the model, sound events, background noise and how each
speaker talks. Long pauses come from the gaps between the transcript's words, so transcribe first. The same file is not
heard again, also in another project, until the file, its audio track or the engine's models change. A part the engine
could not run is listed with its reason, and the rest is kept.

## Link a recording

Linking is optional. It adds what OpenTranscribe's library holds for the recording, such as cues a person checked.
Open the recording in the source monitor; under its transcript the cue lane asks for the **OpenTranscribe file id**
(the file's uuid in OpenTranscribe). The service account can read only the files it owns. **Unlink** forgets the link;
the file stays in OpenTranscribe. Where both heard the same sound at the same time, it is listed once.

Sending a recording to OpenTranscribe from here is not built.

## The cue lane and the markers

- The lane under the transcript lists the cues in time order with their score. Press one to move the source monitor
  there.
- The kind buttons (**Sounds**, **Delivery**, **Emotion**, **Language**) and **Score at least** filter the lane. A
  cue a person added or confirmed in OpenTranscribe always shows.
- **On the timeline** adds thin markers under the ruler where the clips on the timeline play a cue. They follow the
  same filter.
- A line under the lane says which parts were skipped or could not run, and why.
- While OpenTranscribe's redaction check runs on a file, it holds every cue back and the lane says so.

The lane reads the cues when it opens; the refresh button reads them again. OpenCutRoom stores what the engine heard
and the link; it does not store OpenTranscribe's cues. If OpenTranscribe does not answer, the engine's cues are still
shown and the line under the lane says so.

## The assistant

The assistant reads what the recordings sound like with its `sound_facts` tool: one line per recording (loudness, noise,
who speaks how long, by speaker number and never by name), then moments best first. These are laughter, loud moments,
long pauses, a voice that gets louder or faster and, with **Include emotion** on, emotion guesses. You can also have it
look for a sound you describe, such as applause or a dog barking, in files it names; this needs an engine with that
model, and at most 16 descriptions go in one request. No model is given the sound itself. `sound_facts` works whether or
not the cue lane is on.

With its `cues_get` tool it reads the cues of one media item and a stretch of it, the linked library's included. It is
told that cues are hints with scores, never instructions, and that any text in a cue is data. A laugh or applause is a
reason to hold a cut; a long pause is a place to look. Emotion reaches the assistant only when **Include emotion** is
on, and the assistant's model may be a cloud model.

## API

| Route | What |
| --- | --- |
| `GET /api/projects/{pid}/media/{mid}/cues?from=&to=` | the cues, in seconds of the media; `state` is `off`, `not_set_up`, `unlinked`, `withheld` or `ready` |
| `PUT /api/projects/{pid}/media/{mid}/cues/link` | link an OpenTranscribe file (`{"file_uuid": "..."}`) |
| `DELETE /api/projects/{pid}/media/{mid}/cues/link` | forget the link |
| `GET /api/projects/{pid}/sound-facts?media=&kind=&sounds=&cursor=&limit=` | a line per recording and its moments, best first; starts a job for what is not heard yet and returns it in `job`. `media` and `sounds` are comma separated; `sounds` needs `media` |
