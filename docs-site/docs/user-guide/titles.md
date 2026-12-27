# Titles and safe zones

You can make a title by hand, without the assistant. The editor's engine draws it, on your own computer or server, as
a graphic with a transparent background and puts it on the timeline.

## Add a title

1. Move the playhead to where the title should start.
2. Press **Add title** in the editor's header.
3. Choose a **Template** and fill in its fields. Only the first field is required; an empty one is left out.
4. Set how many **Seconds** it lasts, and pick a **Font**, a **Text colour** and an **Accent colour**.
5. Press **Preview** to see it over the picture at the playhead. A preview adds nothing to the project.
6. Press **Add to timeline**.

The title goes on a video track above everything playing at that moment; a new track is made when there is none free.
It is an ordinary clip: move it, trim it, or undo it from the timeline's history.

| Template | Fields | What it looks like |
| --- | --- | --- |
| Title | Title, subtitle | Centred, over the picture |
| Lower third | Name, role | A bar low on the left; higher in an upright video, clear of a phone app's buttons |
| Chapter card | Chapter title, chapter number | A full dark card |
| Place and date | Place, date | Top left |
| Quote | Quote (several lines), said by | Centred, with the picture dimmed |
| Closing credits | Names (one a line), heading | A black screen with the names rolling up |

What you type is shown as you typed it. It is never read as markup.

Designs saved in your styles that have places for words are listed under **From your styles**. A design keeps its own
fonts and colours, so only its words and length can be set.

### Fonts

**Sans serif**, **Serif** and **Monospace** always work. With **Another font** you can name any font installed where
the engine runs: the Docker image has the Liberation fonts, and the desktop app uses your computer's fonts. When a
font is not installed, nothing is added; the dialog says which one is missing and lists installed fonts to choose from.

The engine may also note problems with a drawing, such as text too small to read on a phone. They are shown under the
preview.

## Change a placed title

Select the title's clip, open the **Clip** tab, then **Picture**, and press **Edit title**. Change the words, look or
length and press **Update title**. The clip keeps its place, and its other settings such as fades and position. The
earlier drawing stays in **Media**.

A title can be made longer only as far as the next clip on its track. A graphic with no places for words cannot be
changed here; ask the assistant.

Closing the dialog while a title is being drawn stops the editor waiting for it. It is not put on the timeline, though
the engine may still finish it and list it in **Media**.

## Safe zones

The list at the top right of the player shows a phone format over the picture: **9:16**, **4:5** or **1:1**. The frame
is the largest one of that shape in the middle of your video, what it would cut off is dimmed, and the dashed line marks
where to keep words. The guides are drawn only in the player and are never part of an export.

| Format | Kept clear |
| --- | --- |
| 9:16 | 14% at the top, 35% at the bottom, 6% at each side: what Reels and Stories draw over, after Meta's [guidance for ads](https://www.facebook.com/business/help/980593475366490) |
| 4:5 and 1:1 | A 5% margin, the graphics safe area of SMPTE ST 2046-1 |

While a guide is on, the player says how many captions reach outside it, and outlines the one on screen. The caption's
box is measured with your browser's fonts, so check a close case by eye. To move captions, open the **Clip** tab, then
**Captions**, and change **Height on screen (from the top)**.
