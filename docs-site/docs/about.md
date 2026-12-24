# About and licences

## Licence

OpenCutRoom is free software under the [GNU Affero General Public License v3.0 or later](https://github.com/davidamacey/OpenCutRoom/blob/main/LICENSE) (AGPL-3.0-or-later), the same as the other apps in the suite. You may use, study, change and share it. If you run a changed copy as a service for other people, you must offer them the source of your changed copy.

## Getting the source

The source is at [github.com/davidamacey/OpenCutRoom](https://github.com/davidamacey/OpenCutRoom). A release's source is its tag. Every running copy links to its source in **Settings > About** and under the sign-in form, as section 13 of the licence asks of a program people use over a network.

If you run a changed copy for others, point that link at your own source: build the image with `--build-arg OPENCUTROOM_SOURCE_URL=https://...`, or set `OPENCUTROOM_SOURCE_URL` in the environment of `scripts/build_desktop.sh` or `build_desktop.ps1`. The address must start with `https://`.

## Where the notices are

| Where | What |
| --- | --- |
| Settings > About | the version, the licence, the notices and every third-party licence, each readable in the app; the link to the source |
| `/licenses/` in the running app | the same files as plain text, readable without signing in (`/licenses/LICENSE`, `/licenses/NOTICE`, `/licenses/index.json` lists the rest) |
| `/app/licenses` in the Docker image | the same files |
| the desktop app's `licenses` resource folder | the same files, plus the licences of the programs the package carries |
| [`NOTICE`](https://github.com/davidamacey/OpenCutRoom/blob/main/NOTICE) in the repository | what OpenCutRoom includes and ships, and Scarlet's MIT licence in full |

The third-party files are made when the image or desktop package is built, by `scripts/licenses/third_party.sh`:

- `rust-crates*.txt`: the Rust crates compiled into `cutroom` and the desktop app, with their licence texts ([cargo-about](https://github.com/EmbarkStudios/cargo-about)).
- `npm-page.txt`: the npm packages bundled into the page, as the build itself lists them.
- `npm-cutroom-mcp.txt` and `npm-engine-*.txt`: the production npm packages of the tool server and of Scarlet's engine, assistant host and MCP server ([license-checker-rseidelsohn](https://github.com/RSeidelsohn/license-checker-rseidelsohn)).
- `node.txt`, `chrome-headless-shell.txt`, `go.txt` (the Docker image: Go's licence, for Scarlet's `scarlet-artifacts` helper), `scarlet-runtime/` (whisper.cpp and ggml, the speech runtimes and models), and in the desktop packages `scarlet-net.txt`, `ffmpeg/` (macOS and Windows) and `windows-runtime/` (Windows).

A build stops when a dependency's licence is not one that may ship in an AGPL program. The list is `[licenses] allow` in `deny.toml`; `cargo deny check` applies it to the Rust crates and the same script applies it to the npm packages.

## Built on

- [Scarlet](https://github.com/Forward-Future/scarlet) (MIT): the editing engine, assistant host and tool server, and parts of the player. It is built from a pinned release tag with OpenCutRoom's fixes and editor features applied as patches (`engine/patches/`), which the MIT licence allows.
- The Cropwright interface kit, shared with OpenProcessor, OpenSpeakers and OpenAudio.
- Programs shipped beside it, each under its own licence: Node.js, Chrome for Testing's headless shell, whisper.cpp, and FFmpeg (GPL-3.0-or-later builds in the macOS and Windows packages, with a written offer of their source in `ffmpeg/ffmpeg.txt`). Claude Code is not shipped: the assistant uses the copy you install, under Anthropic's own terms ([AI providers](ai-providers/overview.md#claude-code-in-the-docker-image)).
- Filler-word detection uses the Uhm model, **Powered by [Desert Ant Labs](https://desertant.com)**, under the Desert Ant Labs Source-Available License 1.0: free below 100,000 monthly active devices per platform, with a visible credit (Settings > About). Its weights are not shipped: the engine downloads them from Hugging Face the first time it looks for filler words, and that download accepts the licence. You may not use the model or its results to train a competing model.
- [LTX-Desktop](https://github.com/Lightricks/LTX-Desktop) (Apache-2.0) gave ideas for the generation page. No LTX-Desktop code is copied.
