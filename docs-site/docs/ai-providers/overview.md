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

A provider on the internet is reached through your web proxy when one is set, and one at home never is: see [behind a web proxy](../configuration/environment-variables.md#behind-a-web-proxy).

An `ANTHROPIC_API_KEY` in the server's environment is used whenever no Anthropic key is saved, and the card says **From the server's environment**. A key saved in Settings wins. Removing the saved key goes back to the environment's; to use none, take the variable out of the environment.

Settings also lists the agent programs it finds (`claude`, `codex`, `agy`, `opencode`). Every provider above runs through Claude Code, so the assistant needs it, whichever model you choose.

## Claude Code in the Docker image

The published image holds no agent program: Claude Code's licence may not allow it to be shipped. Bring your own in one of two ways.

- **Mount the one on your computer** (the published image). Install Claude Code from [its setup page](https://code.claude.com/docs/en/setup), then run `./setup-opencutroom.sh` again: it finds the program and offers `docker-compose.claude.yml`, which mounts it read-only. By hand: put `CLAUDE_CODE_HOST_BIN=` followed by the output of `readlink -f "$(command -v claude)"` in `.env`, add `docker-compose.claude.yml` to `COMPOSE_FILE`, and `./opencutroom.sh restart`. The Linux x86-64 build runs in the image.
- **Build your own image with it.** On a clone, set `CLAUDE_CODE_VERSION=2.1.356` (or `latest`) in `.env` and `./opencutroom.sh start --build`. An image built this way is for your own computer only; never push it. `./opencutroom.sh push` always builds without it, and the release check refuses an image that holds it.

Then sign in to Claude, or set another provider, in **Settings**. The desktop app uses the Claude Code installed on your computer.

## Context and compaction

A long session is summarized ("compacted") before it outgrows the model's context. Claude Code knows how long its own
models' context is, and takes 200,000 tokens for any other. If your server gives the local model less, say so, or long
requests fail there. You can also have a session compacted sooner, at 100,000 tokens or more, to send less each turn.

The settings page has no fields for these yet. Send them to [`PATCH /api/assistant`](../api-reference/routes.md), signed
in as [the API overview](../api-reference/overview.md) says:

| Setting | What |
| --- | --- |
| `{"local": {"context_tokens": 32768}}` | the context your server gives the local model. Changing the address or the model removes it, so send it again. |
| `{"local": {"compact_tokens": 100000}}` | compact the local model's sessions at this size |
| `{"claude": {"compact_tokens": 100000}}` | compact Claude's sessions at this size |

`0` removes a setting.

## The default model

You can pick it yourself. Left on **Automatic, local first**, a local model is used when one is set up, and a cloud model only when nothing local is. A cloud model is never chosen for you while a local one is set.

A new chat starts on the default, and the model list marks it **(default)**. A Claude model is matched to the assistant's list by its name, so `claude-haiku-5-5` is the list's `haiku`. If the assistant doesn't offer your default, or it can't be read, the chat asks you to choose a model instead of picking another one.

## Privacy

A cloud model receives what the assistant reads and looks at: your requests, transcripts, names and frames from the footage. A model that can't take images edits from the words and timings alone.
