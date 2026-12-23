// The shapes of cutroom's suite routes (crates/cutroom-suite).

export interface Page<T> {
  items: T[];
  next_cursor: string | null;
}

export interface Library {
  id: string;
  name: string;
  image_count: number | null;
}

export interface Album {
  album_id: string;
  title: string;
  count: number;
  cover_image_id: string | null;
}

export interface Moment {
  t_s: number;
  start_s: number;
  end_s: number;
  time_words: string | null;
  why_words: string | null;
}

export interface Item {
  image_id: string;
  kind: 'photo' | 'video';
  taken_local: string | null;
  duration_s: number | null;
  alt: string | null;
  moment: Moment | null;
}

export interface ItemDetail {
  image_id: string;
  kind: 'photo' | 'video';
  file_name: string;
  taken_local: string | null;
  place: string | null;
  people: string[];
  caption: string | null;
}

export interface Person {
  person_id: string;
  name: string;
  photo_count: number;
}

export interface Memory {
  memory_id: string;
  title: string;
  subtitle: string | null;
  photo_count: number;
  cover_image_id: string | null;
}

export interface SuiteLink {
  project_id: string;
  media_id: string;
  op_project: string;
  image_id: string;
}

export interface MomentRange {
  image_id: string;
  start_s: number;
  end_s: number;
}

/** The body of `POST /api/projects/{pid}/pull`. */
export interface PullRequest {
  op_project?: string;
  item_ids?: string[];
  moments?: MomentRange[];
  memory_id?: string;
}
