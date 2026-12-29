# Generating pictures, video and sound

Generation uses models on your own hardware through [Hearth](../integrations/suite.md#hearth). It is off until a Hearth address is set, and the page says so with a link to **Settings**.

Pictures come from Hearth only. The image generators that come with some assistants (Codex, Gemini and others) are kept switched off, so that no prompt or frame of yours goes to them.

Choose **Generate** at the top of a project, or ask the assistant for a shot.

1. Choose a picture or a video and write a prompt. When a chat model is available, it can write a fuller prompt for you.
2. Choose where it goes: a **New file** in the media bin, or **Fill a gap** between two clips. For a gap, the frames before and after it are shown.
3. Choose the model, size and, for video, length. The list comes from Hearth; a model that can't run now says why. The model's licence is shown below it, in red when Hearth marks it for home use only.

Jobs appear under **Queue**, where you can cancel or retry them. A finished job stays listed for 90 days. After that, its record is deleted when the next job is added; what it made is kept. Results appear under **Generated files** and in the media bin. A clip made for a gap waits in the editor's **Review** tab, and the gap stays empty until you keep it. It goes to the mix that was open when you pressed **Generate**. So does another take of a clip: **Use** proposes it, and it shows **Waits in Review** until you decide. A shot the assistant places on the timeline is a change like any other, and waits for your review.

A first run can take minutes while the model loads.

## AI-generated content

Pictures, video and sound made here are AI-generated. OpenCutRoom adds no visible mark to them. Say so when you publish them where the law or the model's licence asks for it: the LTX-2.x and FLUX licences leave that disclosure to you.

Read the model's licence before you publish or sell a video made with it. Some models may not be used commercially, and not all are open source: see [AI models](../about.md#ai-models).

## First and last frame

A clip made for a gap starts from the last frame of the shot before it. When the model also says it can end on a picture (`last-frame` among its capabilities in Hearth's status) and the clip is as long as the gap, it is given the first frame of the shot after the gap too, so it leads into it. The assistant can name both frames itself. Any other model gets the first frame only. No model in Hearth declares this today.

When the video model cannot be given the second frame and you let the chat model write a fuller prompt, the chat model is shown both frames instead, so the prompt can lead from one to the other. A chat model that takes no pictures is asked with your words alone.

## Music and sound effects

With [OpenSoundRoom](../integrations/suite.md#hearth) behind Hearth, you can make music and sound effects on the **Generate** page or ask the assistant.

On the page, choose **Sound**:

1. Choose **Music** or **Sound effect**, write a prompt and pick a model. Its licence is shown; a model that can't run says why.
2. **Length** starts as the length of the cut, or of the clip when you came from one, kept within what the model can make. **Fit the cut** (or **Fit the selected clip**) puts it back.
3. For music, a model that takes a tempo gets the tempo of the music already in the cut. **Match this cut** reads it again. When the beats are unclear, or the cut has no music, it stays empty.
4. Choose how many **Versions** to make, then **Generate**. Nothing is added to the cut yet.

Under **Queue**, listen to each version. The model and licence are shown with them, and the tempo of new music is measured (**Read tempo** for an older one). **Add to the cut** proposes that version at the time in **Add at**, on the **Music** or **Effects** track; it waits in the editor's **Review** tab. Keys, lyrics and seeds are not on the page yet: ask the assistant for those.

Or ask the assistant for what you want to hear, for example "make twenty seconds of calm piano for the opening" or "add rain on a tent under the camp shot".

- It uses `generate_music` and `generate_sound_effect`. Given a time, the sound is proposed there, on an audio track named **Music** or **Effects**, and waits in **Review** until you keep it. Without one, it only joins the media bin. A track that is taken at that time is left alone and a new one of the same name is added.
- Music can have a tempo, a key and words to sing. Without words it is instrumental. Not every model takes all of these, and each has a shortest and longest length: a request outside them is refused with the reason, not changed.
- The tempo is a wish. Read the beats of the finished file before cutting to it.
- The model, its exact version and its licence are kept with the file. A licence for home use only is said in the answer: read it before you publish or sell a video with that sound.
- **Cancel** ends the work on the server too, and leaves no file.

Without OpenSoundRoom, pictures and video work as before, and a request for sound says why it cannot be made.
