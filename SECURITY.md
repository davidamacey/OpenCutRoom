# Security

## Reporting a vulnerability

Report it privately through [GitHub security advisories](https://github.com/davidamacey/OpenCutRoom/security/advisories/new) on this repository. Do not open a public issue.

## Do not expose it to the internet

OpenCutRoom is meant for your own computer or a home network you trust.

- The web app has **one shared password** (at least 12 characters) and no user accounts.
- It serves **plain HTTP** unless you turn on HTTPS (`CUTROOM_HTTPS_NAMES`). The password and session cookie cross the network in clear text.
- The port binds to `127.0.0.1` by default. `CUTROOM_BIND_ADDR` changes that.
- For anything wider than a trusted network, put a reverse proxy with TLS and its own authentication in front, and never forward the port.

Whoever signs in can read the media folder, change and delete projects, run an assistant that executes tools on the server, and spend any API key that is set up.

## What protects it

- The session is an `HttpOnly`, `SameSite=Strict` cookie, and a wrong password costs a delay.
- Requests from another origin are refused.
- The editing engine listens on loopback only; its token is added by the server and never reaches the browser.
- Suite and model keys stay on the server and are never sent back to the page.
- The container runs as user 1000 with all capabilities dropped except `SYS_CHROOT`, `no-new-privileges`, and a seccomp profile; footage is mounted read-only.

## Data that can leave your machine

- With a cloud model, what the assistant reads and looks at, including transcripts and frames, goes to that provider. A local model avoids this.
- Suite services receive what a feature needs: audio for transcription, prompts and frames for generation, finished films for the library.

Transcripts, text read from pictures, library metadata and model output are treated as untrusted input.

## Scope

This policy covers OpenCutRoom's code in this repository: the Rust service, the interface, the tools package, the
scripts and the compose files. It does not cover the editing engine's own code (Scarlet, reported upstream), model
providers, the other suite apps, or the machine and network you run it on. A fix to the engine that OpenCutRoom ships
as a patch in `engine/patches/` is in scope.

## Supported versions

| Version | Supported |
| --- | --- |
| the latest release | yes |
| earlier | no |

Fixes go to the default branch.
