# See your words appear while you dictate

Size: M\
Depends on: nothing

## Summary

While you speak to the assistant, your words will appear under the message box as you say them, so you can see that you
are being heard and where it went wrong.

They are a preview. When you stop, the whole recording is read once more, as today, and only that text goes into the box.

It works with the transcriber that is built in, on your own server; nothing goes to a cloud. With an OpenTranscribe
engine set up instead, dictation stays as it is now. Because reading again and again takes processor time, it can be
switched off, and it stops by itself when the server is too busy.

Today the page shows "Listening" and a level bar, and the words only after you stop.

## What exists today

This is lane 6 of `docs/design/20_scarlet_1683_features_plan.md` and follows `docs/design/18_dictation_plan.md`. Lane 2
(Send while you speak) is already in 0.5.0. Checked at our `main` after 0.5.0, engine pin `v0.1.1683`. Paths starting
`S/` are in `engine/.scarlet/`; `lib/` is `frontend/src/lib/`.

**The engine has the route:** `POST /speech/local/preview`, multipart field `audio`
(`S/apps/server/src/routes/notes.ts:100-137`); client `engine.speechToText(blob, { signal, local: 'preview' })`
(`S/packages/shared/src/client.ts:663`). It answers `{text}`, empty when nothing was heard, where `/speech` answers an
error.

- At most 512,000 bytes (413 above). 12 s of 16 kHz mono 16-bit sound is 384 KB.
- 409 `local_dictation_changed` unless the transcriber is the local one, it is not a custom program, it is the plain
  Whisper model and its program is the bundled one (`notes.ts:107`, `:116`).
- The sound is written to a temporary file and removed in `finally`.

**When it works in our installs:** the Docker image and the desktop packages have the bundled `whisper-cli`
(`Dockerfile`, `SCARLET_BIN_DIR`; `apps/desktop/src-tauri/src/env.rs:56`), and the engine picks it by itself. With
OpenTranscribe set, `crates/cutroom-server/src/transcription.rs:132` makes the transcriber `custom`, so the engine
refuses with 409. There is nothing to ask beforehand: the first refusal is the answer.

**Nothing of ours blocks it:** multipart passes through the proxy untouched, and cutroom adds the editor's token the
route asks for (`crates/cutroom-server/src/proxy.rs`).

**The page's policy matters.** `crates/cutroom-server/src/security.rs:78` sends `script-src 'self'` and hashes, with no
`data:` or `blob:`. A worklet's script is fetched with the destination `audioworklet`, which is script-like and falls
under `script-src` ([Fetch standard](https://fetch.spec.whatwg.org/#concept-request-destination)), not `worker-src`. So it
must be a real file of our own origin.

**Ours to extend:**

- `lib/dictation/recorder.svelte.ts`: a `MediaRecorder` for the kept recording, and `openMeter` (:22) with an
  `AudioContext` and an analyser for the level.
- `lib/dictation/dictation.svelte.ts`: `#hear` (:36), `#read` (:76), `discard` (:65).
- `lib/components/chat/DictateButton.svelte:165`: the status line under the row.
- `lib/dictation/voiceLevel.ts`: loudness of a block, from Scarlet.
- `lib/test/fakeMicrophone.ts`: the stand-in for tests; its `AudioContext` has no `audioWorklet`.

**Scarlet's page:** `S/apps/web/src/lib/localDictation.ts` (72 lines: the window and the pacing) and `encodeWav16k`,
`encodePcm16k` in `S/apps/web/src/lib/recorder.ts:45-105`. The first imports Scarlet's client and its large recorder, so
port it with credit. It takes samples from a `ScriptProcessorNode`, which is
[deprecated](https://developer.mozilla.org/en-US/docs/Web/API/ScriptProcessorNode): use an `AudioWorkletNode`.

## Design

### What the user sees

- While recording, a line under the status line: the words so far, in the quieter text colour, at most three lines, the
  newest always visible. It starts after about a second of speech.
- After 12 s the preview covers the last 12 s only; it then starts with "…".
- On Stop the line stays, with "Writing it down" above it, until the final words are in the box; then it goes. The final
  words may differ. They alone go into the box, and Send works as now.
- Discard and Escape clear it at once.
- Where previews are refused, or stop, the line just is not there. No message: dictation itself is not affected.
- **Switch:** while recording, a small button in the status line, "Hide words" or "Show words". It is left out once the
  engine has refused previews. The choice is kept in this browser (`localStorage`, key
  `cutroom.dictation.words`), as the shortcuts are. With words hidden, no preview is asked for.

The same line works in every box with a microphone, since it belongs to `DictateButton`.

**Screen readers:** the line is not a live region (`aria-live="off"`): it changes twice a second. The final text in the
box is what is announced, as now.

### Data flow

```text
microphone stream --> MediaRecorder ----------------------------> whole recording --> /speech --> box
             \--> AudioWorkletNode -> blocks of samples -> LiveWords -> WAV, last 12 s -> /speech/local/preview -> line
```

**Pacing** (after Scarlet's): first reading at 0.85 s; then every 0.65 s, never while one is under way, and with a rest
of at least half the time the last one took; only when something was said in the last 0.45 s; after 0.8 s of quiet, one
reading of the tail and no more until speech goes on. Never a queue: a late block waits for the next reading.

**Giving up:**

| What happens | Then |
| --- | --- |
| 409 | no more previews until the page is loaded again: it says how the server is set up |
| any other error, or no answer in 5 s | none for the rest of this recording |
| two readings in a row slower than 3 s | none for the rest of this recording: the server is busy |
| the worklet can't be loaded, no Web Audio | none; the recording goes on |
| Stop, Discard | the reading under way is aborted; its answer is ignored |

The final reading stays `/speech` with the whole `MediaRecorder` recording. A preview never replaces it, and nothing said
can be lost by a preview.

### New parts

```ts
// lib/dictation/wav.ts : encodeWav16k, encodePcm16k (from Scarlet, credited)
// lib/dictation/liveWords.svelte.ts
export class LiveWords {
  text = $state('');
  constructor(read: (sound: Blob, signal: AbortSignal) => Promise<string>, now = () => performance.now()) {}
  /** A block of samples. Decides by itself whether to read. */
  write(block: Float32Array, rate: number): void;
  /** No more readings; keeps the words until `clear`. */
  end(): void;
  clear(): void;
}
```

- `lib/dictation/samples.worklet.js`: an `AudioWorkletProcessor` that gathers blocks to 4,096 samples and posts each to
  the page, transferring its buffer. Plain JavaScript: Vite hands over a file asked for with `?url` as it is, so
  TypeScript would reach the browser uncompiled.
- `lib/dictation/samples.ts`: `import url from './samples.worklet.js?url&no-inline'`, then
  `context.audioWorklet.addModule(url)`, an `AudioWorkletNode` with no output, and its cleanup. Vite turns small files
  into `data:` addresses unless told `no-inline` ([Vite, static assets](https://vite.dev/guide/assets)), and the page's
  policy refuses those. The types for `?url&no-inline` are in Vite 8's `client.d.ts`.
- One `AudioContext` for the level and the samples: take it out of `openMeter`.
- Keep the context's own rate and convert when encoding. Asking for `new AudioContext({ sampleRate: 16000 })` fails in
  Firefox when the microphone runs at another rate.

Worklet rules, from [MDN](https://developer.mozilla.org/en-US/docs/Web/API/AudioWorkletProcessor/process): read each
block's own length and never assume 128; `inputs[0]` can be empty; return `true` while recording and `false` at the end.
Also [AudioWorkletNode](https://developer.mozilla.org/en-US/docs/Web/API/AudioWorkletNode).

No `/api` route, server setting or database change; `openapi.json` and the page's policy must not change.

## Tasks, in order

Standards that apply: Svelte 5 runes and TypeScript, documented browser parts rather than the deprecated one, docs with
behaviour. Checked by `npm run check`, `npm test`, the lint hooks and knip. New tests fall under tiers `unit` and `e2e` as
they are; `scripts/guards/tiers.toml` does not change. See each test fail first.

### 0. Measure first, and stop if it is bad

On a machine with 8 cores and no GPU, with the 0.5.0 image and its speech model already downloaded, send a 12 s WAV
(cut from `frontend/e2e/fixtures/dictation.wav`, repeated) to `/engine/api/speech/local/preview` ten times: idle, then
with an export running. Write the medians into `docs/design/18_dictation_plan.md` §4, without host names.

- Median **under 1 s** in both: on by default.
- **Over 1 s** while exporting: build it, off by default (this is what plan 20 decided).
- **Over 3 s idle:** stop and report. The feature would show words too late to be of use.

### 1. Sound to WAV

- **Add** `lib/dictation/wav.ts`, header in the form of `lib/dictation/voiceLevel.ts`:
  ``// From Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors): `encodeWav16k` and `encodePcm16k` of apps/web/src/lib/recorder.ts at v0.1.1683.``
- **Test (unit)** `wav.test.ts`: 48 kHz to 16 kHz has a third of the samples; the header's sizes, rate and channel count;
  values beyond 1 are clipped and do not wrap; 12 s comes to less than 512,000 bytes.

### 2. The pacing

- **Add** `lib/dictation/liveWords.svelte.ts`.
- **Test (unit)** `liveWords.test.ts` with a fake `read`: nothing before 0.85 s; nothing for silence; never two at once;
  a slow reading is followed by a rest; the window holds 12 s; one reading after a pause; each row of "Giving up"; an
  answer after `end` or `clear` changes nothing; a 409 holds for the next `LiveWords` too, a 500 does not.

### 3. The samples

- **Add** `samples.worklet.js` and `samples.ts`; **change** `recorder.svelte.ts` with an optional
  `onblock(block, rate)` and the shared `AudioContext`. If anything about the worklet throws, recording goes on.
- ESLint and `svelte-check` see a plain `.js` file that uses `AudioWorkletProcessor`, `registerProcessor`: give the file
  its globals in `eslint.config.js`, limited to `**/*.worklet.js`.
- **Change** `fakeMicrophone.ts`: an `audioWorklet` with `addModule`, a fake `AudioWorkletNode`, and `say(block)`.
- **Test (unit)** extend `recorder.test.ts`: blocks arrive; `addModule` rejecting leaves the recording whole; on stop and
  on discard the node is disconnected and the context closed once.

### 4. Joining it up

- **Change** `dictation.svelte.ts`: a `LiveWords` for each recording, made only when words are shown; `end` when the
  recording stops, `clear` when the reading is done, fails or is discarded.
- **Change** `DictateButton.svelte`: the line and the switch, `order-last basis-full` like the status line.
- **Test (unit)** extend `DictateButton.test.ts`: the line shows the preview and the box stays unchanged; the box gets the
  final words only; Escape clears; with words hidden no preview is asked for, and the choice is remembered; a refused
  preview shows nothing and the final still arrives.

### 5. End to end, against the built page

- **Change** `frontend/e2e/dictation.spec.ts` (tier `e2e`): its `stubSpeech` must also answer
  `**/engine/api/speech/local/preview`, or every dictation test now meets the real engine. Add a test: previews answer
  "Cut the" and then "Cut the pauses"; the line shows them; the box is empty until Stop; then it has the final text.
- In the same test keep one uploaded preview and check that it is a WAV with sound in it (not all zeros). This proves
  that the worklet really ran under the page's policy. `scripts/e2e.sh` serves the built page through cutroom, which is
  the only place the policy applies.
- Second test: the preview answers 409; dictation works; only one preview was asked for over two recordings.
- `frontend/e2e/support/monitor.ts` fails a test on any answer of 400 or more, and on any aborted `POST`. Use
  `monitor.allow(pattern, reason)` for the 409, and for the preview aborted by Stop, in those tests only.
- With `E2E_TRANSCRIPT=1`: a real preview gives at least one word of the fixture.

### 6. Documentation

- `docs-site/docs/user-guide/dictation.md`: a section **See the words as you speak** (a preview; final words may differ;
  the switch; not with OpenTranscribe; stops when the server is busy), and in **Where your voice goes** that pieces of the
  recording are read, and deleted, while you speak.
- `docs/design/18_dictation_plan.md` §4: built for the built-in transcriber; OpenTranscribe's live socket still waits.
  Mark lane 6 done in plan 20.
- `CHANGELOG.md` and `docs/design/08_handoff.md` are the coordinator's.

## Security and privacy

- **What leaves the machine:** the last 12 s of sound, again and again, from the browser to the user's own server. No
  cloud: the route refuses any other transcriber, also when the setting changes during a recording. Always call it with
  `local: 'preview'`, never the plain `/speech`, for a preview.
- **Kept nowhere:** the engine deletes each file once read; the page holds at most 12 s of samples and drops them on Stop.
- **The page's policy is not loosened.** No `blob:`, `data:` or `unsafe-*`. If the worklet does not load, fix how it is
  built.
- **Untrusted input:** the words are shown as text only.
- **Bounds:** one reading at a time, 5 s each, 12 s of sound, 512,000 bytes; a recording ends after five minutes as now.
- Keys: none.

## Done when

- [ ] The measurement of task 0 is written down and decides the default.
- [ ] Words appear within about two seconds of speaking, on the built page served by cutroom.
- [ ] Only the final reading goes into the box, and exactly once, also with Send while speaking.
- [ ] With OpenTranscribe set, dictation is as before, with one refused request at most for each page load.
- [ ] Hidden words cause no preview requests.
- [ ] Stop, Discard, Escape and closing the panel leave no request, timer or `AudioContext` behind.
- [ ] The browser's console has no policy error.
- [ ] `npm run check`, `npm test`, knip and the e2e spec pass.

**Needs a person:** a real microphone in Chrome, Firefox and Safari, a Bluetooth headset (silent at first), and the
desktop app's web view on each system. **Needs a real server:** the measurement, and one recording during an export.

## Traps

- **Works in `vite dev`, not in the app.** The dev server sends no such policy and does not inline. Check the built page.
- **Looks done, is not:** previews that are stubbed everywhere. If the worklet never runs, a stub still answers nothing,
  because no request is made; if the samples are zeros, the request is made and the stub answers anyway. Hence the check
  of the uploaded sound.
- **The preview's text put into the box** and then replaced: it would undo what the user typed meanwhile, and Send could
  take it. Never touch the box before the final.
- **`finish()`** (Send while speaking, `dictation.svelte.ts:58`) waits for `#heard`. Previews must not be part of that
  promise, or Send waits for them.
- **A worklet node that is not connected** to the destination may not be run by every browser. Connect it through a
  `GainNode` at 0 if a browser needs that, and never let the user hear themselves.
- **Rolling window:** joining the texts of successive windows doubles words. Show the last answer only.
- **Reusing the last preview as the final** happens in the engine only for `/speech/local/final` and only when the sound
  is identical; ours is WebM and the preview is WAV. Do not count on it.
- **Quiet speakers:** the pacing asks `voiceLevel(block) > 0`, about -55 dB. Do not raise it.
- **Aborting on Stop** matters: otherwise the final reading shares the processor with a preview nobody needs. Check that
  the engine's log shows the preview ended.

## Judgement calls for the owner

- **J1. On or off by default?** Decided by task 0 at one second, as plan 20 says. **Recommended:** keep that rule.
- **J2. A WAV recording and `/speech/local/final` for the last reading,** so that a short dictation can reuse its last
  preview and be ready at once? **Recommended:** not now. It means a second kind of recording (a five-minute WAV is about
  10 MB) and gives up the fallback for other transcribers. Look again if the wait after Stop bothers people.
- **J3. Show words with OpenTranscribe too?** Its live socket needs a token only its own API makes (plan 18 §4).
  **Recommended:** wait for that, and build nothing for it here.
- **J4. The switch in Settings as well?** **Recommended:** no. It is a choice for one browser, and it is where one is
  looking when it annoys.
