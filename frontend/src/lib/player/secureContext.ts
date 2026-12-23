// `crypto.randomUUID` exists only in secure contexts (HTTPS or localhost). The web app is also opened over plain HTTP
// on the home network, where the copied Scarlet stream player (lib/scarlet/cutStream.ts) would throw on it. This
// installs a version 4 UUID from `getRandomValues` (available everywhere) before the player loads, so the copy stays
// verbatim. Scarlet's `newRequestId` cannot be reused: it calls `crypto.randomUUID` once one exists, which would be this.

type Uuid = ReturnType<Crypto['randomUUID']>;

function randomUUIDv4(): Uuid {
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6]! & 0x0f) | 0x40;
  bytes[8] = (bytes[8]! & 0x3f) | 0x80;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

export function ensureRandomUUID(): void {
  const crypto = globalThis.crypto;
  if (!crypto || typeof crypto.randomUUID === 'function') return;
  crypto.randomUUID = randomUUIDv4;
}

ensureRandomUUID();
