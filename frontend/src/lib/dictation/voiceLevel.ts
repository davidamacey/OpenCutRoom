// From Scarlet (MIT, Copyright (c) 2026 Matthew Berman and Scarlet contributors): `voiceLevel` of
// apps/web/src/lib/recorder.ts at v0.1.1666.

/** How loud the voice is, from 0 for silence to 1 for clear speech, from the samples' RMS: about -55 dB to -15 dB. */
export function voiceLevel(samples: ArrayLike<number>): number {
  if (!samples.length) return 0;
  let sum = 0;
  for (let i = 0; i < samples.length; i++) sum += samples[i]! * samples[i]!;
  const db = 20 * Math.log10(Math.sqrt(sum / samples.length) + 1e-8);
  return Math.max(0, Math.min(1, (db + 55) / 40));
}
