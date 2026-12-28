# Architecture

One Rust service, `cutroom`, is the only thing you connect to. It handles the sign-in, serves the Svelte interface, starts and watches the Scarlet engine, passes engine requests through to it, and does the work that is new here: suite connections, generation and exports.

```mermaid
flowchart LR
  B[Browser or desktop window] -->|port 5673| C[cutroom - Rust]
  C -->|loopback| E[Scarlet engine - Node]
  E --> A[Assistant host]
  A --> M[cutroom-mcp]
  M --> C
  A --> L[Claude or a local model]
  C --> H[Hearth]
  C --> T[OpenTranscribe engine]
  C --> P[OpenProcessor]
```

- **Scarlet's engine** holds projects, versions, change review, rendering and export. OpenCutRoom builds it from a pinned release and never keeps a second copy of its data.
- **`cutroom-mcp`** is Scarlet's tool server with a few more tools, so the assistant can generate and search the library.
- **The database** holds only what is `cutroom`'s own: settings, keys, sessions, jobs and takes. It is PostgreSQL in a new Docker install, and SQLite in the desktop app and in older installs ([the database](../operations/database.md)).

The design and its reasons are in [`docs/design/00_plan.md`](https://github.com/davidamacey/OpenCutRoom/blob/main/docs/design/00_plan.md).
