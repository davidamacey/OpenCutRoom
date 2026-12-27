// Reading a Final Cut Pro XML file safely, and the values it is written in. The format is Apple's FCPXML Reference,
// https://developer.apple.com/documentation/professional-video-applications/fcpxml-reference; each part names its page.

export class FcpxmlError extends Error {
  constructor(
    message: string,
    /** Footage the file uses that the project does not have. */
    readonly missing: string[] = []
  ) {
    super(message);
    this.name = 'FcpxmlError';
  }
}

/** The most a file may hold, so a damaged or hostile one cannot tie up the page. */
export const MAX_FCPXML_BYTES = 64_000_000;

/**
 * The file's root. Final Cut writes a bare `<!DOCTYPE fcpxml>`. A file that declares entities or a DTD of its own is
 * refused before it is parsed: nothing in it is expanded or fetched.
 */
export function readFcpxml(text: string): Element {
  if (text.length > MAX_FCPXML_BYTES) throw new FcpxmlError('This file is too large to import.');
  if (/<!DOCTYPE[^>[]*\[/.test(text) || /<!ENTITY/.test(text)) {
    throw new FcpxmlError(
      'This file declares its own XML entities, which Final Cut never does. It was not read.'
    );
  }
  const doc = new DOMParser().parseFromString(text, 'application/xml');
  const root = doc.documentElement;
  if (!root || doc.getElementsByTagName('parsererror').length) {
    throw new FcpxmlError('That is not a Final Cut XML file, or it is damaged.');
  }
  if (root.tagName === 'xmeml') {
    throw new FcpxmlError(
      'This is the older Final Cut Pro 7 XML, which Premiere writes. Export FCPXML or OTIO instead.'
    );
  }
  if (root.tagName !== 'fcpxml') throw new FcpxmlError('That is not a Final Cut XML file.');
  return root;
}

/** Seconds, from a rational such as `1001/30000s` or `5s` (page: Timing Attributes). */
export function parseTime(value: string | null): number | undefined {
  const m = /^\s*(-?\d+(?:\.\d+)?)(?:\/(\d+))?s\s*$/.exec(value ?? '');
  if (!m) return undefined;
  const seconds = Number(m[1]) / Number(m[2] ?? 1);
  return Number.isFinite(seconds) ? seconds : undefined;
}

export const timeOf = (el: Element, name: string): number | undefined =>
  parseTime(el.getAttribute(name));

/** The numbers of a value such as `-5 10`, `1.5` or `-6dB`. */
export function numbers(value: string | null): number[] {
  return (value ?? '')
    .trim()
    .split(/\s+/)
    .map((part) => Number.parseFloat(part))
    .filter(Number.isFinite);
}

export const children = (el: Element, ...tags: string[]): Element[] =>
  [...el.children].filter((child) => tags.includes(child.tagName));

export const child = (el: Element, tag: string): Element | undefined => children(el, tag)[0];

export const isOff = (el: Element): boolean => el.getAttribute('enabled') === '0';

/** What the file holds that the timeline can't, by kind, for the editor to read. */
export class LeftOut {
  private readonly kinds = new Map<string, Set<string>>();

  add(kind: string, name = '') {
    const names = this.kinds.get(kind) ?? new Set();
    if (name) names.add(name);
    this.kinds.set(kind, names);
  }

  lines(): string[] {
    const SHOWN = 5;
    return [...this.kinds].map(([kind, names]) => {
      if (!names.size) return kind;
      const more = names.size > SHOWN ? ` and ${names.size - SHOWN} more` : '';
      return `${kind}: ${[...names].slice(0, SHOWN).join(', ')}${more}`;
    });
  }
}
