// Writes src/lib/api/generated/ (TypeScript types only) from openapi.json, the contract the Rust server writes
// (`crates/cutroom-server/openapi.json`, kept equal to this copy by the server's contract test).
// @hey-api/openapi-ts, types plugin only: https://heyapi.dev/docs/openapi/typescript/plugins/typescript
import { createClient } from '@hey-api/openapi-ts';

await createClient({
  input: 'openapi.json',
  output: { path: 'src/lib/api/generated', postProcess: ['prettier'] },
  plugins: ['@hey-api/typescript'],
});
