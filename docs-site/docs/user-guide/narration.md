# Narration and sound clean-up

OpenCutRoom can speak a text onto the timeline, take the noise out of a clip's sound, and keep or take out one sound
that you describe. Every one of them is **proposed as a change**: nothing is final until you keep it, and your media
files are not altered.

## Set up

Narration and the sound tools need different services.

- **Narration** uses OpenSpeakers. `./setup-opencutroom.sh --openspeakers auto` joins one that runs on this computer
  ([suite integrations](../integrations/suite.md#openspeakers)), or give its address in
  **Settings > OpenSpeakers**. The first value can come from `CUTROOM_OPENSPEAKERS_URL`, and
  `CUTROOM_OPENSPEAKERS_KEY` if something in front of it asks for a key.
- **Clean-up and separation** use the OpenTranscribe audio engine, the one that transcribes. Give its address and
  secret on the OpenTranscribe card under **Settings > Suite connections**. The engine reads the sound from a folder that it and OpenCutRoom
  both mount: see [sound clean-up and separation](../configuration/environment-variables.md#sound-clean-up-and-separation).
  The engine has to offer these two calls; one that does not is reported in the app. `./setup-opencutroom.sh` sets up
  the engine and the folder ([suite integrations](../integrations/suite.md#opentranscribe-engine)).

## Narrate

1. Put the playhead where the narration starts.
2. Press **Narration** in the timeline toolbar.
3. Write the text and pick a voice. Voices are grouped by model; one marked **saved** is a voice you cloned in
   OpenSpeakers. Each model has its own limit on the length of the text, 4096 characters at most.
   The licence of the voice's model is shown below it, in red when it allows no commercial use: do not use such a voice
   in a video that is sold or earns money. Fish Audio voices also show **Built with Fish Audio**.
4. Set the speed (0.5 to 2) if you want to.
5. **Preview** speaks the first 200 characters so you can hear the voice.
6. **Add at** the playhead's time makes the narration and proposes it on a **Narration** audio track. A new track is
   made when that one has no room there.

The narration then waits in the **Review** tab. **Keep** puts it in the cut; until then the timeline does not change.
The same holds for the two tools below.

Keep each narration to a few sentences: short lines are easier to time against the picture.

## AI-generated speech

A narration is made by an AI model. Say so when you publish it where the law or the model's licence asks for it, and do
not pass a cloned voice off as the person speaking. See [AI models](../about.md#ai-models) for the licences.

## Clean a clip's sound

Select one video or sound clip, open the **Sound** tab of the inspector and press **Clean the sound**.

## Keep or take out one sound

In the same place, describe the sound in English (for example `wind` or `a dog barking`), then press **Remove it** or
**Keep only it**. When the audio engine does not offer separation, the reason stands there instead.

**Quality** is **Fast**, **Balanced** (the usual choice) or **Best**, which puts the most work in.

A separation differs from run to run, because the engine starts each one from a random number, its seed. When the result
is weak, press **Try another take**: the same sound of the same clip is separated again, at the quality chosen now. Each
take waits in **Review** as its own change.

To repeat a run exactly, send its seed: the job's result has `seed`, and `POST /api/projects/{pid}/audio/separate`
takes `seed` and `preset`. The page does not offer this.

## What changes

- Only the part of the file that the clip plays is processed. The result is a new file in the media bin.
- A sound clip is pointed at the new file.
- A picture clip is silenced, and the new sound is laid under it on a **Cleaned audio** or **Separated audio** track,
  with the clip's timing, speed, level, fades and effects.
- A clip that cannot be heard is refused: one that is switched off, has its volume at zero, holds a freeze frame or
  sits on a muted track.
- The change goes to the mix you started it from, even when another mix is open by the time the sound is ready. The
  assistant's go to the mix of its request.
- If you trim, replace or delete the clip while the sound is being made, no change is proposed. The new sound stays in the media bin.

A progress bar shows while the work runs, with **Cancel**. One job of each kind runs at a time.

## The assistant

The assistant has the same tools: `list_voices`, `narrate`, `clean_audio` and `separate_audio`. It sees each voice's
licence and is told to pass on a non-commercial one and a credit line. What it makes also
waits in **Review**, and it is told not to plan other edits around it before you keep it.

## API

The routes are listed under [sound and narration](../api-reference/routes.md#sound-and-narration).
