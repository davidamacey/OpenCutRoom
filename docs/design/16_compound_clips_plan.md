# Compound clips

**Status (2026-12-28):** built (engine patches `0021` and `0022`, and the page), ships in 0.4.0. Not built: what §8 leaves
out.

2026-12-28. Builds the `compound-clips` card of [plan 07 wave 7](07_upstream_and_ai_media_plan.md): several clips made
into one clip that holds a small timeline of its own. Engine patch `0021`, then the page.

## 1. What the professional editors do

From the vendors' guides, read 2026-12-28 (sources at the end).

| Final Cut Pro (compound clip), Premiere Pro (nested sequence) | Here |
| --- | --- |
| Select clips, make them one clip in the same place | yes |
| The new clip is trimmed, moved, retimed, keyed and graded like any other | yes |
| Open it, edit inside, and every copy of it follows | yes |
| The copy in the timeline keeps its length when the inside grows; trim it out to show more | yes |
| Break it apart into the clips it was made of | yes |
| A sequence can't be nested in itself | refused |
| Compound clips inside compound clips | yes, three deep |
| A new parent for one copy ("Reference New Parent Clip") | left out |
| A library entry for each compound clip | left out: it lives in the timeline |

## 2. The model

- The timeline gets an optional `compounds`: a list of `{ id, name, tracks, markers }`. It is part of the version, so
  history, undo, mixes and exports need nothing else. A timeline without it parses, is stored and is keyed as before.
- A compound clip is an ordinary **media clip whose `mediaId` is the id of a definition** (`compound_…`). So every edit
  that works on footage works on it: trim, slip, slide, split, speed, reverse, hold, transform, mask, keys, effects,
  transitions, fades, links. A split or pasted clip shares its definition.
- Refused by the schema, each with a sentence: a definition that holds itself at any depth, more than three deep, a
  caption track inside, two definitions with one id, a clip that names a definition that isn't there.

## 3. Edits

| Op | What it does |
| --- | --- |
| `makeCompound` | The chosen clips move into a new definition, on tracks of the same id, name, level, pan and effects, their times counted from the first of them. One clip takes their place. Links to clips left out are dropped. |
| `breakCompound` | The part shown goes back onto the tracks it came from when they are free, else onto new ones above. The definition goes when nothing uses it. |
| `editCompound` | Runs ordinary ops on the tracks of a definition. The clips that play it keep their length and place: where one now runs past the end of the inside, it shows and plays nothing there. |

Each is one undo. `makeCompound` refuses what it can't do without changing the picture or the sound:

- a clip on a locked track, or a caption;
- a picture left out that lies between the chosen ones in the stack, where they play;
- a transition between a chosen clip and one left out.

`breakCompound` refuses a clip that plays backwards, holds a frame, or has a speed ramp: its parts can't do that
apart. Colour, effects, moves and fades set on the compound clip itself come off with it; the page says so.

## 4. How it plays

One step, `played(project, timeline)`, stands before every render, section key and sound mix. The page and the engine
both cut the video into sections to play from the clips laid in place (`planPlaybackSegments`, patch `0022`); the engine
refuses a section it did not cut itself.

- **Plain** (nothing set on the clip that changes the look, or for its sound, the sound): its tracks are laid into the
  timeline where the clip is. The renderer sees the timeline that was there before, so frames and samples are the same,
  the graphics card still draws previews, and a change inside changes the keys of just the sections that show it. An
  adjustment clip or a blend mode inside still reaches what is under the compound clip.
- **Set** (moved, masked, graded, faded, retimed, in a transition, or trimmed through a fade or keys of a clip inside):
  the part a render needs is drawn first to a lossless file with transparency in the render's own temporary folder, and
  the clip plays that file as footage. Its key holds everything inside, and the files it is made of. An adjustment clip
  or a blend mode inside now reaches only what is inside.
- Picture and sound are judged apart, so a fade of the sound leaves the picture as it was.
- A set clip's part is drawn again for each section that needs it, inside that render's own folder; nothing is kept.
  Known limit: a blur from an adjustment clip over a see-through edge inside a set clip darkens that edge a little.
- In an HDR export a set compound clip is drawn in standard range, as a graded clip is, and the export says so.

## 5. Who walks clips

| Place | With a compound clip |
| --- | --- |
| Filter graph, section keys, whole and section sound, loudness, previews on the graphics card, estimates | `played()` first |
| Files a render needs, LUTs, backups, "is this file used" | also read the definitions in use |
| Changed spots, "what changed", waiting reviews | compare what plays, so a change inside is a change |
| Merge of two saves | definitions merge by id |
| Clip limits, transitions | clips inside are held to their recordings; the compound clip itself may run past its inside |
| Chapters from the transcript | read what plays: the words inside are found, at the clip's own speed |
| Scarlet's own checks of an assistant's dialogue edit (slips, repeats, joins heard) | read a compound clip as footage without words |
| Clip replacement, lens correction, camera angles, AI masks | need a file, so refused on a compound clip |

## 6. Exports

Video, audio and stills render it. EDL, OTIO, FCPXML and Premiere XML get it **flattened**: the clips inside, where they
play, as Final Cut's own import here does the other way. What was set on the compound clip itself can't be laid on its
parts, so it is left out and listed. One that is reversed, held or ramped is left out whole and listed.

## 7. Opening one on the page

`<version>~<definition id>` names a definition as a timeline of its own, read only, wherever the engine reads a version.
So the player, sections, stills, scopes and meters work inside it with no new routes. The page keeps the main timeline,
shows the opened one with a bar to go back, and wraps each edit in `editCompound` against the real version. Undo and
redo are the main timeline's. The inside opens at the moment under the playhead, and going back returns to it.

- `session.timeline` stays the whole video; `session.shown` is what the timeline and the player show; `session.place` is
  the playhead, range and selection on the whole video's clock, for what works on that: chat, quick edits, narration,
  library sounds, the export link. Going to a change in review closes what is open.
- The inside is closed when its definition is gone (an undo, the assistant) or another mix is opened.
- Hidden or refused inside, each with a sentence: captions, the video's loudness, steps the engine works out (ducking,
  split sound, restoring words, matching colour, tracking a window), and the tools that send a recording away (AI masks,
  takes, smooth slow motion, sound clean-up, fit music). These last look a clip up by its id in the whole video.
- On the compound clip itself those tools, replace, match frame, beats and shot changes are not offered.
- On the timeline it shows its name, an icon, the pictures of the lowest picture track inside and one waveform of what
  is heard inside, which the page mixes from the peaks of the recordings (the loudest at each moment; levels and fades
  are not drawn, as on any clip).
- The transcript reads what plays, so words inside are found and cut on the whole video's clock.

## 8. Left out

- A separate copy of one compound clip ("reference new parent").
- Captions inside; AI masks and replacing footage on one.
- Compound clips written as such to other editors.
- Wide range in an HDR export for a compound clip changed as a whole.
- Scarlet's dialogue checks inside a compound clip.

## 9. Checks

Red first, in the package each belongs to:

- `packages/timeline`: old timelines keep their hash; make then break gives the clips back; refusals; cycles and depth;
  edit inside; split, trim, speed; merge and undo; changed spots; exports list what they lose.
- `packages/render`: the same frames and samples before and after making one; a set one against the same picture drawn
  by hand; see-through parts; the key changes with the inside and not elsewhere.
- `apps/server`: the `~` version; files a render needs.
- Page: making, opening, editing inside, going back, breaking apart, and the refusals' sentences.

## Sources

- Apple, [Create compound clips in Final Cut Pro](https://support.apple.com/guide/final-cut-pro/create-compound-clips-verca9e8d33/mac)
- Adobe, [Manage nested sequences in Premiere](https://helpx.adobe.com/premiere/desktop/edit-projects/edit-nested-sequences/about-nested-sequences.html)
