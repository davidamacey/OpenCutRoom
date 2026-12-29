# AI masks

Pick a person or a thing in a clip, and a mask follows it from picture to picture. Then cut it out, or blur or grade only it, or everything else.

A separate mask service does the finding and following. OpenCutRoom ships none and no model, and no service that answers it exists yet: the one planned is OpenProcessor's, with Meta's SAM 3. So today the controls are there and masks are off. To write a service of your own, follow [the mask contract](https://github.com/davidamacey/OpenCutRoom/blob/main/docs/design/13_mask_contract.md). **Settings**, **AI masks**, **Mask service address** says where yours runs ([app settings](../configuration/app-settings.md#ai-masks)). Without one, the clip's controls say that masks are off and why. The service is sent the picture you pick on and, to follow the subject, the clip's whole file, so use one on your own computers.

Select a video clip and open the **Clip** tab, then **Picture**, then **Subject mask**. The shape under **Mask** is something else: a line, circle or rectangle you place yourself.

## Pick the subject

Press **Pick on the picture**. The cut pauses and the player shows the clip's own picture, without its effects or anything laid over it.

- **Click** the subject. **Shift-click** what does not belong to it. Without a keyboard, set **A click** to **Leaves out**.
- **Drag** to draw a box around it. A frame has one box for each subject; a new one takes its place.
- **Or say what it is**, such as "the dog", and press **Find it**. The field is there only when the service's model takes words.

What was found is tinted a moment later. Keep clicking until it is right. **Show the mask** switches between the tint, the mask in black and white, and off.

**Add another subject** starts the next one, up to four. They make one mask together. The list below holds every marked frame: press its time to go there, or its cross to remove its marks.

### From the keyboard

Picking puts the keys on the picture.

| Key | What it does |
| --- | --- |
| Arrow keys | move a cross over the picture; with Shift in larger steps |
| Enter | mark the subject at the cross; Shift+Enter does the opposite |
| B | set one corner of a box, and B again the other |
| Backspace | take back the last mark on this frame |
| , and . | one frame back and on |
| Space | play or pause |
| Esc | stop picking |

## Follow it

| Choice | What it means |
| --- | --- |
| **Follow** | the whole clip as it is used, or the part of it in the range marked with I and O |
| **Direction** | both ways from your marks, only forward, or only back |
| **Quality** | better, or fast for a first look; only what the service offers |
| **Use it to** | cut the subject out, or limit the clip's effects and grade to it |

Press **Mask**. At most 60 seconds of a file are followed at once: mark a shorter range for a longer clip. You can go on editing, or press **Cancel**. The result comes back as a change to [review](editing-with-the-assistant.md) and is on the clip only once you keep it.

When the subject cannot be followed to the end, the message says how far it got, and nothing is changed. Your marks stay, so you can add one where it was lost and try again.

## Use it

Once the clip has the mask, these take effect at once and can be undone like any edit:

- **Cut out** shows the subject alone, with the tracks below it around it. **Invert** leaves the subject out instead.
- **Blur or grade this** limits the clip's effects and grade to the subject; **Blur or grade the rest** to everything else. Add the blur or the grade itself under **Colour and picture effects**.
- **Soft edge** and **Grow or shrink** change the edge, in percent of the picture's shorter side.
- **Remove the mask** takes it off.

The mask is made from the clip's file, so it stays on the subject when you trim, slip, split, move, speed up or reverse the clip. A bar shows how much of the clip it covers: a clip made longer, or followed only in part, has none in the rest. The mask is a grey video among the project's media; do not delete it while a clip uses it.

## Fix it

Go to a picture where the mask is wrong and press **Fix from here**. Click what is missing, Shift-click what does not belong, and press **Mask** again. All your marks are sent again, the new ones among them, and the corrected mask comes back to review.

Marks are kept while the project is open. After you leave or reload the page, a fix starts from the marks you make then.

## What it is not good at

- Hair, fur, smoke, glass and motion blur: the edge is hard. A little **Soft edge** helps.
- A subject that leaves the picture and comes back, or passes behind another that looks like it. Add a mark where it is back.
- Small subjects, and ones the same colour as what is behind them.

Final Cut, Premiere and OTIO files do not carry the mask: see [exports](exports.md).
