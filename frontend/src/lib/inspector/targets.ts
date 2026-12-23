// Which of the selected clips a section of the inspector edits.
import {
  findClipLocation,
  type MediaAsset,
  type MediaClip,
  type Timeline,
  type Track,
} from '@scarlet/timeline';

export interface Placed {
  clip: MediaClip;
  track: Track;
}

/** The media clips among `ids`, in the order they play. */
export function selectedMedia(timeline: Timeline, ids: readonly string[]): Placed[] {
  return ids
    .flatMap((id) => {
      const found = findClipLocation(timeline, id);
      return found?.clip.kind === 'media' ? [{ clip: found.clip, track: found.track }] : [];
    })
    .sort((a, b) => a.clip.timelineIn - b.clip.timelineIn);
}

export function mediaClip(timeline: Timeline, id: string): Placed | null {
  return selectedMedia(timeline, [id])[0] ?? null;
}

export type Section = 'sound' | 'picture' | 'transition';

/** Whether a section has anything to set on this clip. */
export function fits(
  placed: Placed,
  section: Section,
  media: ReadonlyMap<string, MediaAsset>
): boolean {
  const asset = media.get(placed.clip.mediaId);
  if (section === 'sound') return asset?.kind !== 'image' && asset?.hasAudio !== false;
  return placed.track.kind === 'video' && asset?.kind !== 'audio';
}

/**
 * The clip a section edits: the one picked, else the first that fits, preferring a sound track for sound (the sound a
 * split moved plays there, apart from its silent picture).
 */
export function targetClip(
  clips: readonly Placed[],
  section: Section,
  media: ReadonlyMap<string, MediaAsset>,
  picked: string | null
): Placed | null {
  const usable = clips.filter((c) => fits(c, section, media));
  const sound = section === 'sound' ? usable.find((c) => c.track.kind === 'audio') : undefined;
  return usable.find((c) => c.clip.id === picked) ?? sound ?? usable[0] ?? null;
}
