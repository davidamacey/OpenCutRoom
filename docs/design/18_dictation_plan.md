# Dictation: speak the request instead of typing it

**Status (2026-12-29):** phase 1, the HTTPS of phase 3 and the permission code of phase 4 are built and ship in 0.4.0.
Phase 2 is not built: section 4 says why. What still needs a live run is in section 7.

The owner asked for dictation "in the app easily", on every operating system, with the audio engine we already have.

## 1. Rules

- The words land in the box, can be edited, and are **never sent unless you press Send**. **Send** (or Enter) in the
  message box during a recording ends it, waits for the words and sends them once, unread. It keeps the draft instead
  when the reading fails or hears nothing, the box is full, the text or the chat changed meanwhile, or the recording was
  thrown away ([20](20_scarlet_1683_features_plan.md) lane 2).
- The sound goes to the user's own server and is discarded there once it is read. No cloud service hears it.
- When the microphone can't be used, the page says why and what to do.
- Dictation of the operating system (macOS, Windows, phone keyboards) keeps working in the same box.

## 2. What exists

| What | Where | Used |
| --- | --- | --- |
| `POST /speech`: a recording in, `{text}` out, the file deleted afterwards | Scarlet `apps/server/src/routes/notes.ts` | yes |
| `POST /speech/warm`: loads the model while the user speaks | same | yes |
| Silence check, trimming, "Thank you." invented from silence, spoken times to clocks | Scarlet `apps/server/src/transcribe/dictation.ts` | yes, inside `/speech` |
| `speechToText`, `warmSpeech` | `@scarlet/shared`, the client we import | yes |
| `/ws/dictation`: words while speaking, through ElevenLabs only | Scarlet | no: a cloud service |
| React button, recorder, hold V | Scarlet `apps/web/src/components/agent/MicButton.tsx`, `lib/recorder.ts`, `lib/speech.ts` | behaviour ported; `voiceLevel` copied |
| Proxy of `/engine/*` with the engine's token | `crates/cutroom-server/src/proxy.rs` | yes, unchanged: an upload that is not JSON streams through |

`/speech` uses whichever transcriber the engine has: the whisper.cpp in the image and the desktop app, or
OpenTranscribe's engine when Settings names one (`crates/cutroom-server/src/transcription.rs` makes that the engine's
own transcriber). So one route serves both, and both are the user's own machines. Our page has no control that picks a
cloud transcriber.

The first dictation on a new install downloads a speech model (190 MB, `dictationWhisperModel` in Scarlet's
`localModel.ts`; none when the footage model is already there).

## 3. Phase 1: the microphone button (built)

- `frontend/src/lib/dictation/recorder.svelte.ts` records with `MediaRecorder` and reads the level with an
  `AnalyserNode`. Scarlet also taps raw samples to skip one FFmpeg call; we do not, because its tap is the deprecated
  `ScriptProcessorNode` and the engine decodes WebM and MP4 itself.
- `support.ts` says why there is no microphone and what to do. `insert.ts` puts words at the cursor through the box's
  own `input` event, so it works for any text box. `keys.ts` holds the shortcut.
- `components/chat/DictateButton.svelte` is the control: click to start and stop, or hold it down and let go. **Alt+V**
  held does the same from the keyboard (Scarlet's V is our select tool). Esc discards. It is in the message box, in the
  answer and **Revise** boxes of Review, in "What to pay attention to" of a style study, and in **Make a video**.
- "Listening" shows only once real sound arrives: a Bluetooth headset sends silence for a second or two first, and
  words said then are lost (Scarlet's finding).
- A recording ends by itself after five minutes, and its words are kept.
- Not ported: the microphone that stays open for a minute after a recording. It starts the next one sooner, but shows
  the browser's recording sign while nobody dictates.

Operating-system dictation: a composition's Enter must not send. The box already ignored `isComposing`; Safari sends
that Enter after the composition ended, with `keyCode` 229, which it now ignores as well. The page's single-key
shortcuts are off in text boxes (`typingTarget`), so dictated letters start nothing.

## 4. Phase 2: words while you speak (not built)

OpenTranscribe's engine has a live WebSocket, `/v1/live` (protocol `ot-live.v1`; source of truth
`crates/ot-engine-live/src/protocol.rs`, exported as `proto/ot_engine/live/v1/live.schema.json`). Read at
`release/v0.7.0`:

- **Sound:** binary frames, a 20-byte header (kind 1, version 1, flags 0, first sample as u64, send time as u64, little
  endian), then 20 to 200 ms of 16-bit mono at 16 kHz.
- **Words:** `partial` replaces the last partial of its `utt`; `final` is added and never changes. `stop` ends it and
  `ended` follows.

What it needs, and why it does not fit yet:

| Need | State |
| --- | --- |
| A graphics card: the engine's `cpu` profile has no live slot | an install without one stays on phase 1 |
| A model: Nemotron streaming (its licence is accepted at the pull) or, slower, Parakeet or Whisper read again each second | not in our default set of models |
| Live slots | our `docker-compose.engine.yml` sets all three counts to 0 |
| Redis: every token is used once, checked there, and refused when Redis does not answer | our own engine has none |
| A token signed with OpenTranscribe's Ed25519 key, for a session its API opened | only its API makes one |
| An engine image that is published | not yet ([10](10_audio_engine_plan.md)) |

The token is the real obstacle. OpenTranscribe's `POST /live/sessions` opens a **recording**: it makes a media file,
archives the sound and transcribes it again. That breaks our rule that dictation is discarded. Making our own tokens
would mean a Redis and a signing key in every install, and posing as OpenTranscribe's API (`iss` is checked).

So no client is written: nothing could call it, and this repo keeps no dead code. The engine already lets named clients
use some routes with their own key ([10](10_audio_engine_plan.md) §3.4). **Ask of OpenTranscribe:** let a named client
open `/v1/live` with that key for a session that is not recorded, needs no Redis and makes no file.

When that exists:

1. `cutroom` gets a WebSocket route that relays to the engine with our key. The browser never holds it. Copy the pump
   and the connection limit of `proxy.rs`.
2. The page taps samples with an `AudioWorklet` beside the `MediaRecorder` and sends frames. It shows `final` words and
   the open `partial` under the box, and puts the text in the box at the end.
3. If the socket is refused or drops, the recording goes to `/speech`, as in phase 1. Nothing said is lost.
4. Test against a fake that speaks the protocol: finals and partials in order, `busy`, a drop in the middle, a refused
   token. The engine's `ot-live-fake-engine` plays a script. Then one live run on a card.

## 5. Phase 3: a secure page on the home network (built, off by default)

Browsers give a page the microphone only in a *secure context*: HTTPS, `localhost` or `127.0.0.1`
([MDN](https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts)). Elsewhere `navigator.mediaDevices` is
`undefined` ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/getUserMedia)). An install on the home
network is plain HTTP, so the button can't work from another computer without one of these:

| Way | Cost to the user | Good for |
| --- | --- | --- |
| On the server itself, `http://127.0.0.1:5673` | none | one computer |
| SSH tunnel to that address | a command each time | a technical user |
| Reverse proxy with a real certificate (Caddy, the home gate) | a domain name and a second program | whoever has one |
| HTTPS in `cutroom`, certificate it makes itself | one line in `.env`, one browser warning per device | most homes |
| HTTPS in `cutroom`, the user's certificate | two lines in `.env`, a certificate to renew | a home with its own certificates |

**Recommendation:** the reverse proxy for whoever has one; for everybody else HTTPS in `cutroom`, off until asked for.

How it is built (`crates/cutroom-server/src/https.rs`):

- `CUTROOM_HTTPS_NAMES` lists the names and addresses people type; `cutroom` makes a certificate for them and keeps it in
  `<data>/secrets`, which the assistant can't read. Or `CUTROOM_HTTPS_CERT_FILE` and `CUTROOM_HTTPS_KEY_FILE` name yours.
- **The same port answers both.** The first byte of a TLS connection is 22 (a handshake record, RFC 8446 §5.1) and no
  HTTP request starts with it. So 5673 stays the only host port, and the health check and the assistant's tools keep
  their loopback `http://` address.
- Libraries: [tokio-rustls](https://docs.rs/tokio-rustls/0.26.6) (already in the build, under `reqwest`) behind axum's
  documented [`Listener`](https://docs.rs/axum/0.8.9/axum/serve/trait.Listener.html), and
  [rcgen](https://docs.rs/rcgen/0.14.12) from the rustls project for the certificate. `axum-server` was the other choice;
  it would replace `axum::serve` and its shutdown to save about 40 lines.
- A handshake runs in its own task with a time limit, so a slow client holds nobody up.
- The certificate made here lasts 825 days, the most Apple's systems accept
  ([Apple](https://support.apple.com/en-us/103769)), and is made again a month before its end or when the names change.
- Plain HTTP keeps working. Sending everybody to HTTPS would show the warning to people who never dictate.

## 6. Phase 4: the desktop app

The window loads `http://127.0.0.1`, which is a secure context. What is left is permission, from the web view and from
the system. Tauri 2.13.1 has
[`on_permission_request`](https://docs.rs/tauri/2.13.1/tauri/webview/struct.WebviewWindowBuilder.html#method.on_permission_request)
for all three. The window shows only our own page (`navigation.rs`), so the handler allows the microphone and leaves
the rest to the default.

| System | Without our change | Built | Then |
| --- | --- | --- | --- |
| Linux (WebKitGTK) | refused without a question | the handler | nothing asks; PulseAudio or PipeWire gives the sound |
| macOS (WKWebView) | the hardened runtime gives no sound | `com.apple.security.device.audio-input` and `NSMicrophoneUsageDescription` | macOS asks once |
| Windows (WebView2) | WebView2 asks, naming `127.0.0.1` | the handler | Windows' own privacy switch for desktop apps still counts |

Measured on 2026-12-29 with WebKitGTK 2.52.6 and its mock microphone: without a handler `getUserMedia` fails with
`NotAllowedError`; with one it works, and `MediaRecorder` gives `audio/mp4`.

## 7. Checks

| Check | Proves |
| --- | --- |
| `frontend/src/lib/dictation/*.test.ts`, `DictateButton.test.ts`, `Composer.test.ts` | states, messages, insertion, hold, Esc, nothing sent unless Send is pressed, each case where Send keeps the draft |
| `frontend/e2e/dictation.spec.ts` | Chromium's fake microphone plays a speech file: the recording reaches `/speech`, the words land in the box. With `E2E_TRANSCRIPT=1` the real whisper.cpp reads it. **Pending its first wave run** |
| `cargo test -p cutroom-server https` | both protocols on one port, the kept certificate, a client that says nothing |

The button itself ran in headless Chromium on 2026-12-29 against a stubbed `/speech`: click, hold, Alt+V and Esc, with
the speech file as the microphone (a silent one gives under 2 KB for the same time, the file 24 KB), and the plain-HTTP
message on an address that is not this computer's. The built `cutroom` with `CUTROOM_HTTPS_NAMES` was opened there too, by a
name that is not this computer's and with the certificate accepted: over HTTP no microphone, over HTTPS on the same port
a secure page with one.

To do by hand, once each: a phone over HTTPS with the made certificate (Chrome on Android, Safari on iOS); the desktop
app on Linux, macOS and Windows with a real microphone; a Bluetooth headset.

## 8. Standards that apply

- `rules/svelte.md`: runes, `#lib` imports, Prettier, ESLint, `svelte-check` and knip as hooks.
- `rules/rust.md`: clippy pedantic, no `unwrap`, `cargo deny` for the two new crates.
- `rules/api.md`: no handler blocks, limits and timeouts on the handshake. No route of ours changes, so neither does the
  contract.
- `rules/database.md`: not touched.
- Docs: `docs-site/docs/user-guide/dictation.md`, the environment variables page and the changelog, in the same change.
- Copied code keeps Scarlet's MIT header with path and tag.
