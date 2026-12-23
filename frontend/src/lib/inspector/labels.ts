// Scarlet's ids for blend modes, keyframe curves and caption styles (`easeInOut`, `screen`), as words. The ids stay the values.

const WORDS: Record<string, string> = {
  expo: 'exponential',
  quad: 'quadratic',
  circ: 'circular',
  color: 'colour',
};

export function readableName(id: string): string {
  const words = id
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .toLowerCase()
    .split(' ')
    .map((word) => WORDS[word] ?? word)
    .join(' ');
  return words.charAt(0).toUpperCase() + words.slice(1);
}
