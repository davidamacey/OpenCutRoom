# API types

The server's API is described by the code: each route carries a `utoipa` annotation, and `crates/cutroom-server/openapi.json` is the document they make. The frontend's TypeScript types are generated from that document, so the two cannot drift.

1. Change a route or its types in Rust.
2. Run the server's tests (`cargo test -p cutroom-server`). The contract test rewrites `crates/cutroom-server/openapi.json` and `frontend/openapi.json` when they are stale and fails once; run it again.
3. Run `npm run gen:api` in `frontend/`. It writes `frontend/src/lib/api/generated/` (types only).
4. Commit all three.

The `api-types-current` hook fails when the generated types do not match `frontend/openapi.json`, and CI runs it too. The running app serves the same document at `/openapi.json`; see the [API reference](../api-reference/overview.md).
