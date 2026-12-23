import { TRACK_GAIN_MAX } from '@scarlet/timeline';
import { describe, expect, it } from 'vitest';
import { DB_FLOOR, dbOf, formatDb, formatPan, gainOf, parseDb } from './mix';

describe('track level in dB', () => {
  it('reads a gain as dB, silence as minus infinity', () => {
    expect(dbOf(1)).toBe(0);
    expect(dbOf(undefined)).toBe(0);
    expect(dbOf(0)).toBe(-Infinity);
    expect(dbOf(TRACK_GAIN_MAX)).toBeCloseTo(24, 6);
  });

  it('turns dB back into a gain, at most +24 dB, and the floor into silence', () => {
    expect(gainOf(0)).toBe(1);
    expect(gainOf(-6)).toBeCloseTo(0.501, 3);
    expect(gainOf(40)).toBe(TRACK_GAIN_MAX);
    expect(gainOf(DB_FLOOR)).toBe(0);
    expect(gainOf(-Infinity)).toBe(0);
  });

  it('writes the level as an editor shows it', () => {
    expect(formatDb(1)).toBe('0.0 dB');
    expect(formatDb(2)).toBe('+6.0 dB');
    expect(formatDb(0.5)).toBe('-6.0 dB');
    expect(formatDb(0)).toBe('-inf dB');
  });

  it('reads what is typed: a number of dB, with or without the unit, or -inf', () => {
    expect(parseDb('-6')).toBeCloseTo(0.501, 3);
    expect(parseDb(' +3 dB ')).toBeCloseTo(1.413, 3);
    expect(parseDb('-inf')).toBe(0);
    expect(parseDb('loud')).toBeNull();
    expect(parseDb('')).toBeNull();
  });
});

describe('formatPan', () => {
  it('names the side and how far', () => {
    expect(formatPan(undefined)).toBe('C');
    expect(formatPan(0)).toBe('C');
    expect(formatPan(-0.5)).toBe('L50');
    expect(formatPan(1)).toBe('R100');
  });
});
