// A fake Hearth for one test. It listens in the test runner, which shares the app's network, so nothing leaves it.
import type { Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { expect, type Page } from '@playwright/test';

const RATE = 8000;

/** A click every half second, as a 16-bit mono WAV. */
export function clicks(seconds: number): Buffer {
  const samples = seconds * RATE;
  const wav = Buffer.alloc(44 + samples * 2);
  wav.write('RIFF', 0);
  wav.writeUInt32LE(36 + samples * 2, 4);
  wav.write('WAVEfmt ', 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(RATE, 24);
  wav.writeUInt32LE(RATE * 2, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write('data', 36);
  wav.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++)
    if (i % (RATE / 2) < 80) wav.writeInt16LE(i % 8 < 4 ? 20_000 : -20_000, 44 + i * 2);
  return wav;
}

/** Point the stack's settings at `server` while `run` goes, then clear them. */
export async function withHearth(
  page: Page,
  server: Server,
  run: () => Promise<void>
): Promise<void> {
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  const data = { hearth_url: `http://127.0.0.1:${port}`, hearth_key: 'e2e' };
  try {
    await expect(await page.request.patch('/api/settings', { data })).toBeOK();
    await run();
  } finally {
    await page.goto('about:blank');
    const cleared = { hearth_url: null, hearth_key: null };
    await expect(await page.request.patch('/api/settings', { data: cleared })).toBeOK();
    server.closeAllConnections();
    server.close();
  }
}
