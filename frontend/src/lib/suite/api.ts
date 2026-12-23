// cutroom's suite routes. The OpenProcessor key stays on the server; the page only talks to `/api`.
import { API_BASE } from '#lib/api/transport.js';
import type {
  Album,
  Item,
  ItemDetail,
  Library,
  Memory,
  Page,
  Person,
  PullRequest,
  SuiteLink,
} from './types.js';

export class SuiteApiError extends Error {
  constructor(
    readonly code: string,
    message: string
  ) {
    super(message);
  }
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`${API_BASE}${path}`, init);
  } catch {
    throw new SuiteApiError('unreachable', 'The server did not answer.');
  }
  const body: unknown = await response.json().catch(() => null);
  if (!response.ok) {
    const error = (body as { error?: { code?: string; message?: string } } | null)?.error;
    throw new SuiteApiError(
      error?.code ?? `http_${response.status}`,
      error?.message ?? `The server answered with status ${response.status}.`
    );
  }
  return body as T;
}

function query(values: Record<string, string | null | undefined>): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) {
    if (value) params.set(key, value);
  }
  const text = params.toString();
  return text ? `?${text}` : '';
}

const id = encodeURIComponent;

export const suite = {
  libraries: () => call<Page<Library>>('/op/projects'),
  albums: (library: string, cursor: string | null) =>
    call<Page<Album>>(`/op/projects/${id(library)}/albums${query({ cursor })}`),
  /** An album's items, or every video when no album is named. */
  items: (library: string, album: string | null, cursor: string | null) =>
    call<Page<Item>>(`/op/projects/${id(library)}/items${query({ album, cursor })}`),
  item: (library: string, image: string) =>
    call<ItemDetail>(`/op/projects/${id(library)}/items/${id(image)}`),
  memories: (library: string, cursor: string | null) =>
    call<Page<Memory>>(`/op/projects/${id(library)}/memories${query({ cursor })}`),
  moments: (library: string, q: string, persons: string[], cursor: string | null) =>
    call<Page<Item>>(
      `/op/moments${query({ op_project: library, q, person: persons.join(','), cursor })}`
    ),
  people: (library: string, cursor: string | null) =>
    call<Page<Person>>(`/op/people${query({ op_project: library, cursor })}`),
  links: (asset: string, library: string | null) =>
    call<Page<SuiteLink>>(`/op/links${query({ asset, op_project: library })}`),
  pull: (project: string, request: PullRequest) =>
    call<{ job: unknown }>(`/projects/${id(project)}/pull`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(request),
    }),
};

export function thumbnailUrl(library: string, image: string): string {
  return `${API_BASE}/op/projects/${id(library)}/thumbnails/${id(image)}`;
}
