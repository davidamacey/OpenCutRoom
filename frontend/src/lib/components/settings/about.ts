/**
 * The licence files this build ships, served read-only at `/licenses` without a session. The build writes
 * `index.json` beside them (scripts/licenses/third_party.sh): the files and where this build's source is offered.
 */

export const LICENCES = '/licenses';
export const LICENCE_FILE = 'LICENSE';
export const NOTICE_FILE = 'NOTICE';

export interface Licences {
  /** Where the Corresponding Source of this build is offered (AGPL-3.0 section 13). */
  source: string;
  /** Paths under `/licenses`, sorted. */
  files: string[];
}

/**
 * Credits shown on every build. Desert Ant Labs' licence for the Uhm filler model asks for a visible "powered by" line
 * linked to desertant.com (Desert Ant Labs Source-Available License 1.0, section 9).
 */
export const CREDITS = [
  {
    what: 'Editing engine',
    name: 'Scarlet',
    href: 'https://github.com/Forward-Future/scarlet',
    note: 'MIT licence',
  },
  {
    what: 'Filler-word detection (Uhm)',
    name: 'Powered by Desert Ant Labs',
    href: 'https://desertant.com',
    note: 'Desert Ant Labs Source-Available License 1.0',
  },
] as const;

const TIMEOUT_MS = 20_000;

async function get(path: string): Promise<Response> {
  const response = await fetch(`${LICENCES}/${path}`, { signal: AbortSignal.timeout(TIMEOUT_MS) });
  if (!response.ok) throw new Error(`The server answered ${response.status}.`);
  return response;
}

function isLicences(value: unknown): value is Licences {
  const v = value as Partial<Licences> | null;
  return (
    typeof v?.source === 'string' &&
    v.source.startsWith('https://') &&
    Array.isArray(v.files) &&
    v.files.every((file) => typeof file === 'string')
  );
}

/** The build's list. Throws a sentence the page can show. */
export async function loadLicences(): Promise<Licences> {
  let response: Response;
  try {
    response = await get('index.json');
  } catch {
    throw new Error(
      'This build has no licence files. They are made by the image and desktop builds.'
    );
  }
  const value: unknown = await response.json().catch(() => null);
  if (!isLicences(value)) throw new Error('The licence list of this build could not be read.');
  return value;
}

/** One file as text: only a file the list names. */
export async function readLicence(licences: Licences, file: string): Promise<string> {
  if (!licences.files.includes(file))
    throw new Error(`${file} is not a licence file of this build.`);
  return (await get(file)).text();
}

/** Everything but the program's own licence and NOTICE. */
export function thirdParty(licences: Licences): string[] {
  return licences.files.filter((file) => file !== LICENCE_FILE && file !== NOTICE_FILE);
}
