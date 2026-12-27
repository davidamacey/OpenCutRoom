// cutroom's suite routes. The OpenProcessor key stays on the server; the page only talks to `/api`.
import type { Marks, MediaFactsPage } from '#lib/api/generated/types.gen.js';
import { apiGet, apiPost, apiRequest } from '#lib/api/http.js';
import type { Job } from '#lib/api/jobs.js';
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

/** Longer than cutroom waits for OpenProcessor (30 s, and one retry), so its answer arrives, not our deadline. */
const TIMEOUT_MS = 90_000;

const call = <T>(path: string) => apiGet<T>(path, { timeoutMs: TIMEOUT_MS });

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
  facts: (project: string, cursor: string | null) =>
    call<MediaFactsPage>(`/projects/${id(project)}/media-facts${query({ cursor })}`),
  mark: (project: string, media: string, marks: Marks) =>
    apiRequest<Marks>('PUT', `/projects/${id(project)}/media/${id(media)}/marks`, marks),
  pull: (project: string, request: PullRequest) =>
    apiPost<{ job: Job }>(`/projects/${id(project)}/pull`, request, { timeoutMs: TIMEOUT_MS }),
};

export function thumbnailUrl(library: string, image: string): string {
  return `${API_BASE}/op/projects/${id(library)}/thumbnails/${id(image)}`;
}
