// J, K and L as editors know them: L plays forward and J backward, faster on each press, and K stops.

export interface Shuttle {
  direction: -1 | 0 | 1;
  rate: number;
}

export const STOPPED: Shuttle = { direction: 0, rate: 1 };
const FASTEST = 4;

export function shuttle(current: Shuttle, key: 'j' | 'k' | 'l'): Shuttle {
  if (key === 'k') return STOPPED;
  const direction = key === 'l' ? 1 : -1;
  const rate = current.direction === direction ? Math.min(FASTEST, current.rate * 2) : 1;
  return { direction, rate };
}
