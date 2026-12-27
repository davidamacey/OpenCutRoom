# Generating pictures and video

Generation uses models on your own hardware through [Hearth](../integrations/suite.md#hearth). It is off until a Hearth address is set, and the page says so with a link to **Settings**.

Choose **Generate** at the top of a project, or ask the assistant for a shot.

1. Choose a picture or a video and write a prompt. When a chat model is available, it can write a fuller prompt for you.
2. Choose where it goes: a **New file** in the media bin, or **Fill a gap** between two clips. For a gap, the frames before and after it are shown.
3. Choose the model, size and, for video, length. The list comes from Hearth; a model that can't run now says why.

Jobs appear under **Queue**, where you can cancel or retry them. A finished job stays listed for 90 days. After that, its record is deleted when the next job is added; what it made is kept. Results appear under **Generated files** and in the media bin. A clip made for a gap waits in the editor's **Review** tab, and the gap stays empty until you keep it. It goes to the mix that was open when you pressed **Generate**. So does another take of a clip: **Use** proposes it, and it shows **Waits in Review** until you decide. A shot the assistant places on the timeline is a change like any other, and waits for your review.

A first run can take minutes while the model loads.

## First and last frame

A clip made for a gap starts from the last frame of the shot before it. When the model also says it can end on a picture (`last-frame` among its capabilities in Hearth's status) and the clip is as long as the gap, it is given the first frame of the shot after the gap too, so it leads into it. The assistant can name both frames itself. Any other model gets the first frame only. No model in Hearth declares this today.

When the video model cannot be given the second frame and you let the chat model write a fuller prompt, the chat model is shown both frames instead, so the prompt can lead from one to the other. A chat model that takes no pictures is asked with your words alone.
