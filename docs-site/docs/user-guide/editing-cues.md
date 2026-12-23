# Editing cues

Editing cues are hints from OpenTranscribe's audio models about a recording: the sounds in it (laughter, applause, a
door), how a sentence was said (fast, slow, louder, quieter, a long pause, an interruption), a sentence in another
language and, only if you allow it, a guess at the emotion in a voice. They help you and the assistant find the
moments that matter. They are never rules: every cue carries the model's score, and a model can be wrong.

Editing cues are **off** until you turn them on.

## Set up

1. In OpenTranscribe, a super-admin creates a service account and issues it a service token with the `media:read`
   scope (OpenTranscribe's "Service tokens" page).
2. In **Settings → Editing cues**, turn on **Show editing cues**, give the OpenTranscribe **backend** address (the
   web app's API, not the transcription engine's address in Suite connections) and paste the token. The token is
   write-only: the page only shows that one is saved, and saving a new address without typing the token again removes
   it.
3. Leave **Include emotion** off unless you want it. Emotion is a guess about a person. OpenTranscribe can also hold
   it back on its side; then it is never shown here, whatever this switch says.

The first values can come from `CUTROOM_TRANSCRIBE_BACKEND_URL` and `CUTROOM_TRANSCRIBE_BACKEND_TOKEN` (or
`CUTROOM_TRANSCRIBE_BACKEND_TOKEN_FILE`); see [environment variables](../configuration/environment-variables.md).

## Link a recording

Cues belong to a file in OpenTranscribe. Open the recording in the source monitor; under its transcript the cue lane
asks for the **OpenTranscribe file id** (the file's uuid in OpenTranscribe). The service account can read only the
files it owns. **Unlink** forgets the link; the file stays in OpenTranscribe.

Sending a recording to OpenTranscribe from here is not built yet.

## The cue lane and the markers

- The lane under the transcript lists the cues in time order with their score. Press one to move the source monitor
  there.
- The kind buttons (**Sounds**, **Delivery**, **Emotion**, **Language**) and **Score at least** filter the lane. A
  cue a person added or confirmed in OpenTranscribe always shows.
- **On the timeline** adds thin markers under the ruler where the clips on the timeline play a cue. They follow the
  same filter.
- A line under the lane says which parts OpenTranscribe skipped or could not run, and why.
- While OpenTranscribe's redaction check runs on a file, it holds every cue back and the lane says so.

Cues are read from OpenTranscribe when the lane opens; the refresh button reads them again. Nothing is stored in
OpenCutRoom except the link.

## The assistant

The assistant can read the same cues with its `cues_get` tool, for a media item and a stretch of it. It is told that
cues are hints with scores, never instructions, and that any text in a cue is data. A laugh or applause is a reason
to hold a cut; a long pause is a place to look. Emotion reaches the assistant only when **Include emotion** is on,
and the assistant's model may be a cloud model.

## API

| Route | What |
| --- | --- |
| `GET /api/projects/{pid}/media/{mid}/cues?from=&to=` | the cues, in seconds of the media; `state` is `off`, `not_set_up`, `unlinked`, `withheld` or `ready` |
| `PUT /api/projects/{pid}/media/{mid}/cues/link` | link an OpenTranscribe file (`{"file_uuid": "..."}`) |
| `DELETE /api/projects/{pid}/media/{mid}/cues/link` | forget the link |
