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

**Test** tries what is typed on the card before you save it, and saves nothing. A saved key is sent only to the address it was saved with, so type the key again to test a new address, and again when you save one: saving a new address without it removes the saved key. A Claude subscription token can't be checked until it is saved.

An `ANTHROPIC_API_KEY` in the server's environment is used whenever no Anthropic key is saved, and the card says **From the server's environment**. A key saved in Settings wins. Removing the saved key goes back to the environment's; to use none, take the variable out of the environment.

Settings also lists the agent programs it finds (`claude`, `codex`, `agy`, `opencode`). Only Claude Code is included in the Docker image.

## The default model

You can pick it yourself. Left on **Automatic, local first**, a local model is used when one is set up, and a cloud model only when nothing local is. A cloud model is never chosen for you while a local one is set.

A new chat starts on the default, and the model list marks it **(default)**. A Claude model is matched to the assistant's list by its name, so `claude-haiku-5-5` is the list's `haiku`. If the assistant doesn't offer your default, or it can't be read, the chat asks you to choose a model instead of picking another one.

## Privacy

A cloud model receives what the assistant reads and looks at: your requests, transcripts, names and frames from the footage. A model that can't take images edits from the words and timings alone.
