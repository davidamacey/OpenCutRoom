# Suite integrations

OpenCutRoom can use other self-hosted apps. Each is optional. Set its address and key in **Settings**, or give first values in `.env` (see [environment variables](../configuration/environment-variables.md)). The server holds the keys; the browser never gets them.

**Test** on the OpenProcessor, Hearth, OpenTranscribe and OpenSpeakers cards tries what is typed before you save it, and saves nothing. It says whether the service answers and takes the key. A saved key is sent only to the address it was saved with, so type the key again to test a new address, and again when you save one: saving a new address without it removes the saved key.

An address on this computer or your own network is always reached directly. For one on the internet, OpenCutRoom uses the standard proxy variables when they are set: see [behind a web proxy](../configuration/environment-variables.md#behind-a-web-proxy).

In Docker, use `docker-compose.suite.yml` to share a network with them (setup offers it when the network exists). See [installation](../installation/install.md#gpu-encoding-and-suite-services).

## OpenProcessor

[OpenProcessor](https://github.com/davidamacey/OpenProcessor) is the photo and video library. With it you can start a project from an album, a memory, a search for a moment or a named person, open a project from a library link, and send finished films back.

The key is a person's OpenProcessor API key. Reading needs the `library.read` and `curation.read` scopes; sending films needs `curation.write`. For films to be picked up, register the films folder as a source in OpenProcessor.

What comes across is limited: place names, never coordinates, and only people somebody has named. Only the items you pick are copied.

## OpenTranscribe

[OpenTranscribe](https://github.com/attevon-llc/OpenTranscribe)'s engine gives transcripts with a time for every word, which cutting by text and captions use. Give its address and its secret. While it does not answer, the engine keeps its own transcription, and the app asks again by itself, at least every five minutes. Clearing the address stops sound being sent there, and the engine goes back to its own transcription.

## Hearth

Hearth is the gateway to the image and video models. It powers [generation](../user-guide/generating.md). Which models exist is read from it.

## Sound and narration

Narration uses OpenSpeakers. Give its address on the **OpenSpeakers** card in Settings; the Narrate dialog and the assistant's voice tools work once it answers and has a voice ready. OpenSpeakers has no keys of its own, so leave the key empty unless something in front of it asks for one. Cleaning up and separating a clip's sound uses the OpenTranscribe audio engine, which has to offer those calls (the app says so if it does not) and reads the sound from a shared folder: see [sound clean-up and separation](../configuration/environment-variables.md#sound-clean-up-and-separation).
