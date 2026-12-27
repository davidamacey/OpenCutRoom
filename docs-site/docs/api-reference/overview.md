# API overview

The browser talks only to the `cutroom` server, on port 5673. Its own routes are described by an OpenAPI 3.1 document, served by the running app at `/openapi.json` and committed in the repository as `crates/cutroom-server/openapi.json`. A test keeps the committed file equal to the code, and the frontend's types are generated from it (see [API types](../developer-guide/api-types.md)).

| Prefix | What | Sign-in |
| --- | --- | --- |
| `/auth` | sign in and out, and the session | none |
| `/healthz` | 200 when the editing engine is ready, else 503 | none |
| `/api` | OpenCutRoom's own API: settings, the assistant, jobs, files, generation, the library, exports | session cookie |
| `/engine` | the editing engine's API and WebSocket, passed through with the engine's token | session cookie |
| `/tools` | the tool server for Open WebUI, with its own OpenAPI document | a tool key |
| `/openapi.json` | the document for `/auth`, `/healthz` and `/api` | none |
| `/licenses/` | the licence, NOTICE and third-party licence files, read-only plain text; `index.json` lists them and names the source ([About and licences](../about.md)) | none |

## Signing in

`POST /auth/login` with `{"password": "..."}` sets an `HttpOnly`, `SameSite=Strict` session cookie. Send it back on every call. `GET /auth/session` says whether the cookie is still good; `POST /auth/logout` ends it. Requests whose origin is not the app's own are refused, so call it from the same host name you sign in on.

```bash
read -rs -p 'Password: ' PW; echo
jar=$(mktemp)
jq -n --arg p "$PW" '{password: $p}' \
    | curl -sS -c "$jar" -H 'content-type: application/json' -d @- http://127.0.0.1:5673/auth/login
curl -sS -b "$jar" http://127.0.0.1:5673/api/status
rm -f "$jar"; unset PW
```

## Conventions

- Lists are paged with a cursor, never an offset, and have an upper bound on their size.
- Long work (renders, generation, transcription, exports) starts a job and answers at once; follow it with `GET /api/jobs/{id}` and stop it with `POST /api/jobs/{id}/cancel`. A library pull that is stopped or runs out of time still lists, in the job's `result`, the items it had copied.
- When too many jobs are waiting, a route that starts one answers 429 with a `Retry-After` header in seconds and starts nothing (the export routes answer 503 with the same header).
- Keys are write-only: they are never in an answer.
- Answers are compressed (brotli or gzip, as the `Accept-Encoding` header asks), on `/api` and `/engine` alike. Video, sound, pictures, raw bytes and range answers are sent as they are.
- The page's hashed files under `/_app/immutable/` are sent with `Cache-Control: public, max-age=31536000, immutable`; the HTML with `no-cache`, so an update shows on the next load. A reverse proxy in front should keep these headers.

The routes are listed in [routes](routes.md). The editing engine's own API is Scarlet's and is not described here.
