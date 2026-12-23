// A track's level and pan as an editor reads and types them. The engine stores the level as a linear gain (1 is
// unchanged, 0 silent, at most TRACK_GAIN_MAX = +24 dB) and the pan from -1 (left) to 1 (right).
import { TRACK_GAIN_MAX } from '@scarlet/timeline';

/** The bottom of the level slider: there and below is silence. */
export const DB_FLOOR = -60;
/** The top of the level slider: the most the engine takes. */
export const DB_CEILING = 20 * Math.log10(TRACK_GAIN_MAX);

/** The level in dB of a track's gain; a track that sets none plays at 0 dB. */
export function dbOf(gain: number | undefined): number {
  return 20 * Math.log10(gain ?? 1);
}

/** The gain of a level in dB, held to what the engine takes. */
export function gainOf(db: number): number {
  if (db <= DB_FLOOR) return 0;
  return Math.min(TRACK_GAIN_MAX, 10 ** (db / 20));
}

export function formatDb(gain: number | undefined): string {
  const db = dbOf(gain);
  if (!Number.isFinite(db)) return '-inf dB';
  const tenths = Math.round(db * 10) / 10;
  return `${tenths > 0 ? '+' : ''}${(tenths === 0 ? 0 : tenths).toFixed(1)} dB`;
}

/** The gain of a typed level ("-6", "+3 dB", "-inf"), or null when it is not one. */
export function parseDb(text: string): number | null {
  const value = text.trim().toLowerCase().replace(/db$/, '').trim();
  if (value === '-inf' || value === '-infinity') return 0;
  if (!/^[+-]?\d+(\.\d+)?$/.test(value)) return null;
  return gainOf(Number(value));
}

export function formatPan(pan: number | undefined): string {
  const amount = Math.round(Math.abs(pan ?? 0) * 100);
  if (amount === 0) return 'C';
  return `${(pan ?? 0) < 0 ? 'L' : 'R'}${amount}`;
}
