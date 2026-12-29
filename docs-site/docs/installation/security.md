# Security

OpenCutRoom is meant for your own computer or a home network you trust. Report a vulnerability privately, as [SECURITY.md](https://github.com/davidamacey/OpenCutRoom/blob/main/SECURITY.md) describes.

## Do not expose it to the internet

- The web app has **one shared password** (at least 12 characters) and no user accounts.
- It serves **plain HTTP** unless you turn on [HTTPS](#https-on-the-home-network). The password and session cookie cross the network in clear text.
- The port binds to `127.0.0.1` by default. `CUTROOM_BIND_ADDR` changes that.
- For anything wider than a trusted network, put a reverse proxy with TLS and its own authentication in front, and never forward the port.

Whoever signs in can read the media folder, change and delete projects, run an assistant that executes tools on the server, and spend any API key that is set up.

## What protects it

- `./setup-opencutroom.sh` generates a long random password and keeps `.env` and the data folder readable only by their owner.
- The session is an `HttpOnly`, `SameSite=Strict` cookie, and changing the password ends every session made with the old one.
- A wrong password costs a delay. One sign-in attempt is checked at a time for each address, and eight in all; the rest are turned away at once, not queued, so a flood from one computer does not hold up another. Behind a proxy that hides addresses, everyone counts as one.
- Every answer that is not a page of the app carries `Content-Security-Policy: default-src 'none'; sandbox`, so a file such as an SVG thumbnail cannot run anything when opened by itself.
- Requests from another origin are refused. So are requests to `/api` and `/engine` that the browser says another page made (`Sec-Fetch-Site` other than `same-origin` or `none`), another app on the same host or a sibling domain included. Browsers send that header over HTTPS and on `localhost`.
- The PostgreSQL database of a new install is on an internal network with no published port. Its password is a file, never a variable, mounted into the containers that need it.
- The editing engine listens on loopback only; its token is added by the server and never reaches the browser.
- Suite and model keys stay on the server and are never sent back to the page.
- The container runs as user 1000 with all capabilities dropped except `SYS_CHROOT`, `no-new-privileges`, a seccomp profile and a read-only root file system; footage is mounted read-only.
- The [Open WebUI tools](../integrations/open-webui.md) use their own keys, stored only as hashes.

## HTTPS on the home network

The app can answer HTTPS on the same port as plain HTTP. It keeps the password and your footage private on the way, and a browser on another computer needs it for [dictation](../user-guide/dictation.md): the microphone works only on a secure page. It is off until you ask for it.

### With a certificate the app makes

1. In `.env`, list the names and addresses you type to reach the app, without `https://` or a port:

   ```bash
   CUTROOM_HTTPS_NAMES=cutroom.local,192.0.2.10
   ```

2. Run `./opencutroom.sh start`.
3. Open `https://` and the same address, such as `https://192.0.2.10:5673`. The browser warns once on each device that it does not know who made the certificate. Go on only if you are on your own network and typed the address yourself.

The certificate and its key are in `secrets/https.json` in the data folder, which the assistant cannot read. It lasts 825 days. A start in its last 30 days, or after you change the names, makes a new one, and the browser warns again.

### With your own certificate

Put the certificate (with its chain) and the key, both PEM, in `secrets/` in the data folder, readable by user 1000 only, and set:

```bash
CUTROOM_HTTPS_CERT_FILE=/data/secrets/https.crt
CUTROOM_HTTPS_KEY_FILE=/data/secrets/https.key
```

Restart the app after you renew it. The app does not start with a key that does not belong to the certificate, or with only one of the two.

### What stays the same

Plain HTTP still answers, and nobody is sent from one to the other. HTTPS does not make the app fit for the internet: there is still one password and no accounts. If you already have a reverse proxy with a certificate, use that and leave this off.

## Behind the home gate

A home gate is a reverse proxy on your own network that signs each person in once and then passes them through to your apps. `docker-compose.gate.yml` lets OpenCutRoom accept that sign-in, so it does not ask for the password again. It is off unless you add the file.

A request is signed in when it carries both:

- `X-Gate-Secret` with the secret this app and the gate share, and
- `Remote-User` with the person's name.

The gate sets both on every request and replaces any copy a browser sent. No cookie is made for such a request, and no header gives anyone more rights: OpenCutRoom has no accounts or roles. Without the right secret the headers are ignored and the password is asked as usual; a `Remote-User` without it is logged once per peer each hour. None of these headers reaches the editing engine.

The gate's own cookie goes along with some requests that other pages make, so the other-page refusal above matters most here.

To set it up:

1. Put the gate's secret for this app in a file of 32 or more printable ASCII characters without spaces, mode 600, owned by user 1000. `secrets/` in the checkout is git-ignored.
2. In `.env`, add `docker-compose.gate.yml` at the end of `COMPOSE_FILE` and set `CUTROOM_GATE_SECRET_HOST_FILE` to that file and `CUTROOM_PUBLIC_URL` to `https://cutroom.home.<domain>`.
3. In the gate, add the app with the id `opencutroom` and the upstream `opencutroom-app:5673` (the container name; it follows `COMPOSE_PROJECT_NAME`). The gate makes the network `gate_opencutroom` for it, which only the gate's proxy and this app join.
4. Run `./opencutroom.sh start`.

`docker-compose.gate.yml` joins that network and no other shared one: Docker answers a container's name on every network it joins, so on one gate network for all apps, one app could answer another's lookups.

The app does not start if the secret file is missing, unreadable, too short or holds other characters, or if `CUTROOM_PASSWORD` is not set. It warns at start if other users can read the file.

Anyone the gate lets through gets everything a password holder gets, so limit this app in the gate to the people you would give the password to.

### Signing out

By default **Sign out** ends only this app's own session, not the gate's sign-in: the next request is signed in again. To have **Sign out** end both, set `CUTROOM_GATE_LOGOUT_URL` in `.env` to the gate's sign-out page, for example `https://auth.home.<domain>/logout` (Authelia 4.39 has no sign-out an app can call, so the browser is sent to its page). After ending its own session the app then sends the browser there.

It must be an `https` address; the app does not start with anything else. It applies only when the gate's secret is set, and only to a sign-out that came through the gate: signing out at `http://127.0.0.1:5673` stays in the app.

### The way back in

The host port (`CUTROOM_PORT`, 5673 unless set) answers `127.0.0.1` only, where the password still works. If the gate is down, open `http://127.0.0.1:5673` on that computer, or forward the port over SSH (`ssh -L 5673:127.0.0.1:5673 <server>`). To go back without the gate, remove `docker-compose.gate.yml` from `COMPOSE_FILE`, set `CUTROOM_BIND_ADDR` as you had it, and start again.

## Data that can leave your machine

- With a cloud model, what the assistant reads and looks at, including transcripts and frames, goes to that provider. A local model avoids this. See [AI providers](../ai-providers/overview.md).
- Suite services receive what a feature needs: audio for transcription, prompts and frames for generation, finished films for the library.

Transcripts, text read from pictures, library metadata and model output are treated as untrusted input.

## Backups

A backup made by `./opencutroom.sh backup` holds the database with your keys and a copy of `.env` with the password. Keep the `backups/` folder private.
