# Direct play of an untouched clip: plan

Card `direct-play` in [07](07_upstream_and_ai_media_plan.md), finding in [06](06_next_steps.md) §6, item in
[08](08_handoff.md) §3. State: **closed 2026-12-28. Direct play is not built;
item 1 of "What to do instead" is (§1.1).** Written 2026-12-28 against 0.3.0 and Scarlet
`v0.1.1666` with our patches. Engine paths below are inside `engine/.scarlet/`.

## 1. Verdict: the card as written is not worth building

Direct play needs a preview copy, and the engine makes preview copies by itself only where a hardware encoder exists
(`apps/server/src/services/sourcePreviews.ts`, `prepareSourceProxies`: `hardwareProxies(...).then(gpu => gpu ? ...)`).
Those are the servers where a section already renders fast. Servers without a GPU, where the wait is long, have no
copy to play.

| Case | Today | With direct play | Source |
| --- | --- | --- | --- |
| GPU, playhead parked a few seconds | no wait: 0–12 s already buffered, picture moving within 0.5 s of Play | same | editor pass 2026-12-23, `03-log.txt` |
| GPU, cold stretch | sections 30 ms–1 s; 1–5 s with other renders running | saves about the section time | editor pass, B1 |
| GPU, the worst spike seen (13 s at load 286) | that section held three cuts | little: it was not one clip | editor pass, `06-churn.txt` |
| No GPU, 1080p original | 2.1–2.4 s per 4 s section | no copy exists | measured, below |
| No GPU, 4K original | 10.6–13.1 s per 4 s section: slower than it plays | no copy exists | measured, below |
| No GPU, but a 540p copy exists | 1.2 s (from 1080p), 1.8 s (from 4K) | saves about that much, first play only | measured, below |

Measured 2026-12-28 on this host at load average about 190, `nice -n 10`, 8 threads, picture only, the engine's preview
settings (540 lines, `libx264 veryfast crf 23`), one to three runs each. The footage was synthetic noise, the 4K file at
about 270 Mb/s, so 4K is an upper bound. The engine's own overhead and the sound mix are not in these times. No browser was used.

Three more facts shrink the gain:

- **A music bed, a caption or a title over the clip turns it off**, and so does loudness on the mix. Most finished cuts
  have one of them for most of their length. It helps early rough cuts.
- **Sections are cached by content.** Only the first play of a stretch waits. Since `liveUpdate.ts`, an edit elsewhere
  no longer restarts the stream, which was half of the original complaint.
- **It adds a second media element**, a hand-over between two clocks and a second sound path to the part of the app
  the owner judges against Final Cut.

### What to do instead

Both help every stretch, including graded, titled and mixed ones, and leave one element with one clock.

1. **Make preview copies without a GPU too** (first; small, one engine patch). In `prepareSourceProxies`, queue videos
   taller than the preview height even when no hardware encoder answers. The existing queue already runs one at a time
   and yields to playback (`editorFirst`). On the numbers above a 4K section goes from 10.6–13.1 s to 1.8 s, from
   slower than it plays to faster. Cost: one full decode and encode per file, about what playing it through once costs
   today, plus the disk space.
2. **Send a section's first pictures while it renders** (second; medium, one engine patch). The page already asks for
   this (`progressive=1`) and plays fragments as they come, but the engine feeds them only from its native renderer
   (`packages/render/src/nativeMovie.ts` is the only caller of `PlaybackMux.receive`), which our Linux image does not
   have, and `segments.ts` allows only two hardware encoders. Feeding it from the FFmpeg renderer too would show a
   picture after the first half-second fragment: in the one run the host did not stall, 1.4 s instead of 2.5 s (1080p
   original); 0.8 s instead of 2.4 s from a copy. Two other runs stalled for 5–22 s before the first fragment, so
   this must be measured again on a quiet host before it is built.

**Decision (coordinator, 2026-12-28):** `direct-play` is closed. Item 1 is built now. Item 2 is not: its one good run and
two stalled ones say nothing until it is measured on a quiet host. Sections 2 to 8 stay as the design of direct play,
in case it is ever wanted.

### 1.1 Item 1 as built: preview copies without a GPU

Engine patch `0018-software-preview-copies.patch`. Upstream had no setting for this (`SCARLET_BACKGROUND_PREP=0` only turns
all background work off), so the patch adds one, off by default: `SCARLET_SOFTWARE_PROXIES=1`. `docker-compose.yml` sets it
for the web app and `.env` can turn it off. The desktop app does not set it.

- **Which videos:** with no hardware encoder, those taller than the preview height. The engine's own queue, job, copy
  format and settings are used as they are, so a copy that exists is not made again, projects that already exist get
  theirs on their next playback, and a long file resumes from its 30 s parts after a restart.
- **Bounds:** one copy at a time. FFmpeg runs at nice 19, with a quarter of the cores (one to four threads) for each of
  decoding, scaling and encoding. This covers the parts, the sound and the join, and a copy that falls back from a GPU. No
  copy starts while the disk is critical or memory is low; it keeps its place in the queue.
- **Why nice at the spawn:** the engine's `editorFirst` lowers background processes on macOS and Windows only.
- **Side effects, all upstream behaviour that now lasts longer on a CPU server:** a file cannot be removed while its copy
  is being made, its project cannot be moved, backed up or purged, and the long read-ahead scans (faces, picture cuts)
  wait for the copies.
- **Tests:** `sourcePreviews.test.ts`, `proxy.test.ts`, `exec.test.ts` and `cli.test.ts` in the patch;
  `tests/shell/test_opencutroom.sh` for the default. Still to check in a wave: a 4K file on a server started without a
  GPU, played before and after its copy is ready.

**Cost per minute of footage**, measured 2026-12-28 with the patched `makeProxy` in one pass, no GPU, four threads a step,
load average 119 to 153 on 48 threads. The footage was a real 720p clip scaled up with noise added, 60 s at 30 fps:

| Source | Processor time | Wall time | Copy |
| --- | --- | --- | --- |
| 1080p H.264, 25 Mb/s | 89 s | 45, 98 and 118 s | 5.8 MB |
| 4K H.264, 80 Mb/s | about 250 s | 155 and 312 s | 5.8 MB |

The wall times are those of the lowest priority on an overloaded host. The 4K processor time is worked out from the total of
four runs. Not measured: an idle host, a small machine (where 4K can take several times its length), HEVC or 10-bit files.

## 2. What counts as untouched

A new pure module, `frontend/src/lib/player/direct.ts`, answers `directStretch(project, timeline, time)`: the clip,
its source offset and the end of the stretch, or null. It reads the timeline as `asHeard` gives it. **It fails closed:**
a clip, track or timeline key it does not know turns direct play off, so a new engine property is never ignored.

**Exactly one clip plays.** In the stretch, one enabled media clip on a visible, heard video track, and no other enabled
clip on any track that is visible or heard: no second picture above or below, no music, no caption, no colour clip.

| Level | Property | Must be |
| --- | --- | --- |
| Timeline | `audioEffects` | none enabled |
| Timeline | `background`, `captionStyle`, `markers`, `name` | any (nothing shows them here) |
| Track | `hidden`, `muted` | false |
| Track | `solo` | any, as long as the track is heard (`trackHeard`) |
| Track | `volume`, `pan` | 1 or absent; 0 or absent |
| Track | `effects` | none enabled |
| Track | `locked`, `name`, `captionStyle` | any |
| Clip | `kind`, `enabled` | `media`, true |
| Clip | `speed`, `speedKeyframes`, `reverse`, `freezeFrame` | 1; absent or empty; not true; not true |
| Clip | `transform` | absent, or every field at its default |
| Clip | `mask`, `subjectMask`, `keyframes`, `opacityKeyframes`, `volumeKeyframes` | absent or empty |
| Clip | `opacity`, `volume`, `blendMode` | 1, 1, absent or `normal` |
| Clip | `audioFadeIn`, `audioFadeOut`, `videoFadeIn`, `videoFadeOut` | 0 |
| Clip | `effects` | none enabled |
| Clip | `audioTrack` | absent, or the file's own choice (the copy holds that track only) |
| Clip | `transitionIn`, on this clip and on the next one on its track | absent |
| Clip | `sourceIn`, `timelineIn` | on a frame of the project's rate |
| Clip | `id`, `mediaId`, `sourceOut`, `label`, `link`, `shot`, `splitEdit`, `pictureLayer` | any (`splitEdit` only records an edit) |

**The file** (`MediaAsset`): `kind` video, `status` ready, `hasAlpha` false, no `color.hdr` and no `color.log` (a Log
file's copy keeps the Log picture and the render converts it), `previewMode` absent, `fps` equal to the project's,
`previewClock` present with `startPts` and `videoStart` 0, and the project's aspect ratio within one preview pixel
(otherwise the letterbox differs).

**The copy:** `GET /media/:id/playback-cache` says `ready` and gives a `fileKey`. The page never starts a copy itself.
`/media/:id/proxy` is not used: without the old-style file it serves the original.

**The player:** forward play only, at any shuttle rate. Off in reverse, in Before/After, and when less than one second of
the stretch is left.

## 3. Playing and the hand-over

A second `<video>` lies over the first, hidden. Its source is `engine.sourceCacheUrl(id, fileKey)`, read with byte
ranges as the source monitor's file is. `direct.ts` decides; `directElement.ts` drives the element; the controller
says which of the two gives the playhead.

1. **Start.** Only when Play is pressed, the stream has no future data at the playhead (`readyState < 3`), and the
   stretch qualifies. The direct element seeks to the source time and plays. If the stream becomes ready first, it wins.
2. **Meanwhile** the stream's element stays paused and is moved to the hand-over point: the next section boundary at
   least one second ahead inside the stretch, else the cut that ends it. Its reads run at playback priority. If that
   section isn't ready in time, the point moves to the next boundary.
3. **Swap only at that point.** The stream is parked on exactly that frame. When the direct element presents the frame
   before it (`requestVideoFrameCallback`, `mediaTime`), the stream starts; the page shows it when it has presented its
   first frame, then pauses the direct element. The stream always starts on the exact frame, so no frame can be
   skipped. The cost of a slow start is the last direct frame held a little longer, at most two frames.
4. **At a cut** with nothing rendered behind it, the last direct frame holds and the page says "Rendering the preview",
   as now. The direct element never plays past the cut and never goes straight on to a second clip.
5. **Pause, seek, step, reverse, an edit to the stretch, an error, or a copy that is gone:** back to the stream at once,
   at the same playhead. An edit is checked again with section 2's rule.

No swap in the middle of a section: two elements have no shared clock, and MDN says the frame callback gives no strict
guarantee of staying in step with the video and can come one screen refresh late.

## 4. Sound

- The copy has the file's chosen track as stereo AAC. The section has the engine's mix as FLAC. For an untouched clip they
  are the same sound at the same level, apart from AAC coding. A mono file's level through both paths is unproven and is
  checked in the browser (section 8).
- One element sounds at a time. At the swap the direct element ramps to silence over 10 ms while the stream starts.
- `Meter` makes one source node per element and keeps it for life. The direct element gets its own from the same audio
  context, and `Meters.svelte` is given the element that is playing. With meters off, neither goes through Web Audio.
- The Play press is the user gesture, so the second element may sound. A refused `play()` falls back to the stream.

## 5. Browser support

- **The copies** are MP4 with H.264 High, 8-bit 4:2:0, a key frame every half second, and AAC (`packages/render/src/proxy.ts`).
- **The stream already needs more:** H.264 High and FLAC through Media Source. MDN lists H.264 in MP4 for all versions of
  Chrome, Edge, Firefox, Opera and Safari, with Firefox relying on the system's codecs. So no browser that plays the cut
  lacks the picture codec. AAC is asked for with `canPlayType('video/mp4; codecs="avc1.640028, mp4a.40.2"')`; an
  empty answer turns direct play off.
- `requestVideoFrameCallback` has been in every main browser since October 2024 (MDN, Baseline 2024). Without it, direct
  play is off; there is no timer fallback.
- The Linux desktop window (WebKitGTK) plays through GStreamer. The package depends on `gstreamer1.0-libav`, but two
  elements at once are untried there: off in the desktop app until driven by a person.

Pages read, 2026-12-28:
[requestVideoFrameCallback](https://developer.mozilla.org/en-US/docs/Web/API/HTMLVideoElement/requestVideoFrameCallback),
[canPlayType](https://developer.mozilla.org/en-US/docs/Web/API/HTMLMediaElement/canPlayType),
[seeked](https://developer.mozilla.org/en-US/docs/Web/API/HTMLMediaElement/seeked_event) (promises the position, not the
picture, hence the frame callback),
[createMediaElementSource](https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/createMediaElementSource),
[autoplay](https://developer.mozilla.org/en-US/docs/Web/Media/Guides/Autoplay),
[video codecs](https://developer.mozilla.org/en-US/docs/Web/Media/Guides/Formats/Video_codecs),
[SourceBuffer.changeType](https://developer.mozilla.org/en-US/docs/Web/API/SourceBuffer/changeType),
[Media Source Extensions](https://www.w3.org/TR/media-source-2/) §5.5.8.

**Not chosen: the copy's bytes in the stream's own buffer.** It would keep one clock. But the sound codec changes at every
swap, `changeType` is not in every main browser (MDN: limited availability), and a stretch that starts between key
frames loses its pictures up to the next one (§5.5.8 drops frames until a random access point).

## 6. Files

| File | Change |
| --- | --- |
| `frontend/src/lib/player/direct.ts` (new) | section 2's rule and the choice of hand-over point; pure |
| `frontend/src/lib/player/directElement.ts` (new) | the second element: seek, play, frame callback, sound ramp, dispose |
| `frontend/src/lib/player/controller.svelte.ts` | which element gives the playhead; start, swap, fall back |
| `frontend/src/lib/components/player/Player.svelte` | the second `<video>`; the playing element to `Meters` |
| `frontend/e2e/playback.spec.ts` | section 8's checks that can be automated |
| `docs-site/docs/architecture/overview.md`, `docs-site/docs/user-guide/timeline-and-transcript.md` | what plays when |

`stream.ts` and the copied `scarlet/cutStream.ts` stay as they are. No engine, Rust or API change. Standards: `svelte.md`
(thin page; types from the engine's own schema), lint, format and type hooks, docs in the same change.

## 7. Tests, red first

In `direct.test.ts`:

1. Every key of the engine's `MediaClip`, `Track`, `Timeline` and `Transform` schemas is in the rule's table. A pin with a
   new property fails here until someone decides about it.
2. One case per row of section 2 that must turn it off, each starting from a clip that qualifies.
3. Music, a caption or a second picture that overlaps part of the clip ends the stretch where it starts.
4. A muted music track, a disabled clip and a disabled effect do not turn it off.
5. The hand-over point: a section boundary at least one second ahead, else the cut.

In `controller.test.ts`, with fake elements:

1. A ready stream never starts the direct element.
2. The stream is started on the hand-over frame and shown only after its first frame; the playhead never goes back and
   never skips a frame.
3. Pause, seek, J, an edit to the stretch and an error each return to the stream at the same playhead.
4. The two elements are never both audible.

## 8. What the wave must check in a browser

In Chrome, Firefox and Safari, on a server with a GPU and one without:

- A clip with burnt-in frame numbers, recorded from the page: no number missing at a swap inside a clip or at a cut, and
  none held longer than two frames.
- Time from Play to the first moving picture on a cold stretch, direct play on and off, ten runs each. **Less than half a
  second better at the median on both servers: do not ship it.**
- A steady tone across a swap: no click and no gap over 10 ms. Stereo and mono level within 0.5 dB of the section's.
- Colour of the direct picture against the section's on bars: no visible step at the swap.
- Meters move through a swap; sound still plays with meters off.
- Adding music, a caption or a grade while the direct element plays returns to the stream without a jump.
