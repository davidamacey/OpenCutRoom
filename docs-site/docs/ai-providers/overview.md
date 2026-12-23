# AI providers

The assistant needs a model. Set one up in **Settings**. Keys are stored in the data folder, readable only by OpenCutRoom, and are never shown again.

| Provider | What you give it | Where the model runs |
| --- | --- | --- |
| Claude subscription | sign in from the settings page, or paste a token from `claude setup-token` | Anthropic |
| Anthropic API key | the key; billed per token | Anthropic |
| OpenRouter | a key | OpenRouter |
| Local model | the address of a server with an Anthropic-style API, such as vLLM, and whether the model takes images | your hardware |
| Ollama | an address, or nothing for Ollama on the same computer | your hardware |
| Custom endpoint | an address and a key; a key is only sent over HTTPS or to the same computer | wherever it is |

Each has a test button. Settings also lists the agent programs it finds (`claude`, `codex`, `agy`, `opencode`). Only Claude Code is included in the Docker image.

## The default model

You can pick it yourself. Left on **Automatic, local first**, a local model is used when one is set up, and a cloud model only when nothing local is. A cloud model is never chosen for you while a local one is set.

## Privacy

A cloud model receives what the assistant reads and looks at: your requests, transcripts, names and frames from the footage. A model that can't take images edits from the words and timings alone.
