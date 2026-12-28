// Builders for timeline tests. Each value goes through Scarlet's own schema, so a fixture cannot drift from it.
import {
  AdjustmentClip,
  Clip,
  MediaAsset,
  Timeline,
  Track,
  type MediaClip,
  type TrackKind,
} from '@scarlet/timeline';

export const FPS = 30;

export function media(
  id: string,
  timelineIn: number,
  sourceIn: number,
  sourceOut: number,
  extra: Partial<MediaClip> = {}
): MediaClip {
  return Clip.parse({
    kind: 'media',
    id,
    mediaId: 'm1',
    timelineIn,
    sourceIn,
    sourceOut,
    ...extra,
  }) as MediaClip;
}

export function caption(id: string, timelineIn: number, timelineOut: number, text = id): Clip {
  return Clip.parse({ kind: 'caption', id, timelineIn, timelineOut, text });
}

export function adjustment(
  id: string,
  timelineIn: number,
  timelineOut: number,
  extra: Partial<AdjustmentClip> = {}
): AdjustmentClip {
  const effects = [{ type: 'color', params: { saturation: 0 }, enabled: true }];
  return AdjustmentClip.parse({
    kind: 'adjustment',
    id,
    timelineIn,
    timelineOut,
    effects,
    ...extra,
  });
}

export function track(id: string, kind: TrackKind, clips: Clip[] = []): Track {
  return Track.parse({ id, kind, name: id, clips });
}

export function timeline(tracks: Track[]): Timeline {
  return Timeline.parse({ version: 'v1', projectId: 'p1', tracks });
}

export function asset(
  id: string,
  duration: number,
  kind: MediaAsset['kind'] = 'video'
): MediaAsset {
  return MediaAsset.parse({
    id,
    kind,
    name: `${id}.mp4`,
    path: `${id}.mp4`,
    duration,
    hasAudio: kind !== 'image',
  });
}

export function assets(...list: MediaAsset[]): Map<string, MediaAsset> {
  return new Map(list.map((a) => [a.id, a]));
}
