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

## AI models

OpenCutRoom ships none of the models below. They run in the services you connect, which may offer only some of them, or others. Published weights are not always open source: check the last columns before you publish or sell a video. The licences were read on their publishers' pages on 27 December 2026; the page behind each link is what counts. **Settings > About** shows the same list.

### Pictures and video (Hearth)

| Model | Licence | Open source? | Limits and credit |
| --- | --- | --- | --- |
| LTX-2.5 (Lightricks) | [LTX-2.x Community License Agreement](https://github.com/Lightricks/LTX-2/blob/main/LICENSE-2_x) | **no** | Organisations with a yearly revenue of 10 million US dollars or more need a paid licence for commercial use. |
| FLUX.3 Image Klein (Black Forest Labs) | [FLUX Kommunity License](https://huggingface.co/black-forest-labs/flux-3-image-klein/blob/main/LICENSE.md) | **no** | Non-commercial use; commercial use of its pictures only below a yearly revenue of 5 million US dollars. |
| FLUX.2 dev and FLUX.2 klein 9B (Black Forest Labs) | [FLUX Non-Commercial License](https://github.com/black-forest-labs/flux2/blob/main/model_licenses/LICENSE-FLUX-NON-COMMERICAL) | **no** | The model may be run for non-commercial purposes only. |
| FLUX.2 klein 4B (Black Forest Labs) | [Apache-2.0](https://huggingface.co/black-forest-labs/FLUX.2-klein-4B) | yes | none |
| Qwen-Image 2512 (Qwen) | [Apache-2.0](https://huggingface.co/Qwen/Qwen-Image-2512) | yes | none |

### Music and sound effects (Hearth)

| Model | Licence | Open source? | Limits and credit |
| --- | --- | --- | --- |
| ACE-Step 1.5 XL turbo (ACE-Step) | [MIT](https://huggingface.co/ACE-Music/acestep-v15-xl-turbo) | yes | none |
| MOSS-SoundEffect v2.0 (OpenMOSS) | [Apache-2.0](https://huggingface.co/OpenMOSS-Team/MOSS-SoundEffect-v2.0) | yes | none |

### Voices (OpenSpeakers)

| Model | Licence | Open source? | Limits and credit |
| --- | --- | --- | --- |
| Kokoro 82M (hexgrad) | [Apache-2.0](https://huggingface.co/hexgrad/Kokoro-82M) | yes | none |
| Qwen3-TTS (Qwen) | [Apache-2.0](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice) | yes | none |
| Orpheus 3B (Canopy Labs) | [Apache-2.0](https://huggingface.co/canopylabs/orpheus-3b-0.1-ft) | yes | none |
| CosyVoice 2 (FunAudioLLM) | [Apache-2.0](https://huggingface.co/FunAudioLLM/CosyVoice2-0.5B) | yes | none |
| Parler-TTS mini (Parler-TTS) | [Apache-2.0](https://huggingface.co/parler-tts/parler-tts-mini-v1) | yes | none |
| Dia 1.6B (Nari Labs) | [Apache-2.0](https://huggingface.co/nari-labs/Dia-1.6B-0626) | yes | none |
| VibeVoice (Microsoft) | [MIT](https://huggingface.co/microsoft/VibeVoice-Realtime-0.5B) | yes | none |
| Chatterbox (Resemble AI) | [MIT](https://huggingface.co/ResembleAI/chatterbox) | yes | none |
| F5-TTS (SWivid) | [CC-BY-NC-4.0](https://huggingface.co/SWivid/F5-TTS) | **no** | Non-commercial use only. Versions for other languages have licences of their own. |
| Fish Audio S2 Pro (Fish Audio) | [Fish Audio Research License](https://huggingface.co/fishaudio/s2-pro/blob/main/LICENSE.md) | **no** | Research and non-commercial use only; commercial use needs a licence from Fish Audio. Built with Fish Audio |

### Transcripts and sound tools (OpenTranscribe engine)

| Model | Licence | Open source? | Limits and credit |
| --- | --- | --- | --- |
| Parakeet TDT 0.6B v2 and v3 (NVIDIA) | [CC-BY-4.0](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) | open licence, credit required | Speech recognition by Parakeet TDT, © NVIDIA Corporation, CC BY 4.0, converted to another file format. |
| pyannote speaker-diarization-community-1 (pyannote.audio) | [CC-BY-4.0](https://huggingface.co/pyannote/speaker-diarization-community-1) | open licence, credit required | Speakers found with speaker-diarization-community-1 by pyannote.audio (Hervé Bredin and others), with speaker embeddings by WeSpeaker, CC BY 4.0, converted to another file format. |
| Whisper (OpenAI) | [MIT](https://huggingface.co/openai/whisper-large-v3-turbo) | yes | none |
| SAM Audio (Meta) | [SAM License](https://github.com/facebookresearch/sam-audio/blob/main/LICENSE) | **no** | Commercial use is not ruled out; military, nuclear and weapons uses are. |

### Photo and video library (OpenProcessor)

| Model | Licence | Open source? | Limits and credit |
| --- | --- | --- | --- |
| InsightFace face models (InsightFace) | [Non-commercial research only](https://github.com/deepinsight/insightface#license) | **no** | The project's code is MIT; the trained models are not. |
| SAM 3 (Meta) | [SAM License](https://github.com/facebookresearch/sam3/blob/main/LICENSE) | **no** | Commercial use is not ruled out; military, nuclear and weapons uses are. |
| Perception Encoder (PE-Core) (Meta) | [Apache-2.0](https://huggingface.co/facebook/PE-Core-L14-336) | yes | none |
| MobileCLIP2 (Apple) | [Apple Machine Learning Research Model License](https://huggingface.co/apple/MobileCLIP2-S2) | **no** | Research use only. |

Voices for other languages based on F5-TTS have licences of their own; look at each one's page. The language model behind the assistant is the one you choose, under its provider's terms ([AI providers](ai-providers/overview.md)). The Uhm filler-word model is described under [Built on](#built-on).

What these models make is AI-generated. The LTX-2.x and FLUX licences ask you to say so where the law requires it.

## Built on

- [Scarlet](https://github.com/Forward-Future/scarlet) (MIT): the editing engine, assistant host and tool server, and parts of the player. It is built from a pinned release tag with OpenCutRoom's fixes and editor features applied as patches (`engine/patches/`), which the MIT licence allows.
- The Cropwright interface kit, shared with OpenProcessor, OpenSpeakers and OpenAudio.
- Programs shipped beside it, each under its own licence: Node.js, Chrome for Testing's headless shell, whisper.cpp, and FFmpeg (GPL-3.0-or-later builds in the macOS and Windows packages, with a written offer of their source in `ffmpeg/ffmpeg.txt`). Claude Code is not shipped: the assistant uses the copy you install, under Anthropic's own terms ([AI providers](ai-providers/overview.md#claude-code-in-the-docker-image)).
- Filler-word detection uses the Uhm model, **Powered by [Desert Ant Labs](https://desertant.com)**, under the Desert Ant Labs Source-Available License 1.0: free below 100,000 monthly active devices per platform, with a visible credit (Settings > About). Its weights are not shipped: the engine downloads them from Hugging Face the first time it looks for filler words, and that download accepts the licence. You may not use the model or its results to train a competing model.
- [LTX-Desktop](https://github.com/Lightricks/LTX-Desktop) (Apache-2.0) gave ideas for the generation page. No LTX-Desktop code is copied.
