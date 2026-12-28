// Which of the selected clips a section of the inspector edits.
import {
  ADJUSTMENT_EFFECTS,
  findClipLocation,
  type AdjustmentClip,
  type MediaAsset,
  type MediaClip,
  type Timeline,
  type Track,
} from '@scarlet/timeline';

/** A clip with a look of its own: footage, or an adjustment clip over what is under it. */
export type LookClip = MediaClip | AdjustmentClip;

export interface Placed<C extends LookClip = MediaClip> {
  clip: C;
  track: Track;
}

/** The footage and adjustment clips among `ids`, in the order they play. */
export function selectedLooks(timeline: Timeline, ids: readonly string[]): Placed<LookClip>[] {
  return ids
    .flatMap((id) => {
      const found = findClipLocation(timeline, id);
      return found?.clip.kind === 'media' || found?.clip.kind === 'adjustment'
        ? [{ clip: found.clip, track: found.track }]
        : [];
    })
    .sort((a, b) => a.clip.timelineIn - b.clip.timelineIn);
}

export const isMedia = (placed: Placed<LookClip>): placed is Placed => placed.clip.kind === 'media';

/** Whether this clip can carry an effect of this type. */
export const carries = (clip: LookClip, type: string): boolean =>
  clip.kind === 'media' || (ADJUSTMENT_EFFECTS as readonly string[]).includes(type);

/** The media clips among `ids`, in the order they play. */
export function selectedMedia(timeline: Timeline, ids: readonly string[]): Placed[] {
  return selectedLooks(timeline, ids).filter(isMedia);
}

export const lookClip = (timeline: Timeline, id: string): Placed<LookClip> | null =>
  selectedLooks(timeline, [id])[0] ?? null;

export function mediaClip(timeline: Timeline, id: string): Placed | null {
  return selectedMedia(timeline, [id])[0] ?? null;
}

export type Section = 'sound' | 'picture' | 'transition';

/** Whether a section has anything to set on this clip. */
export function fits(
  placed: Placed<LookClip>,
  section: Section,
  media: ReadonlyMap<string, MediaAsset>
): boolean {
  if (!isMedia(placed)) return section === 'picture' && placed.track.kind === 'video';
  const asset = media.get(placed.clip.mediaId);
  if (section === 'sound') return asset?.kind !== 'image' && asset?.hasAudio !== false;
  return placed.track.kind === 'video' && asset?.kind !== 'audio';
}

/**
 * The clip a section edits: the one picked, else the first that fits, preferring a sound track for sound (the sound a
 * split moved plays there, apart from its silent picture).
 */
export function targetClip(
  clips: readonly Placed<LookClip>[],
  section: Section,
  media: ReadonlyMap<string, MediaAsset>,
  picked: string | null
): Placed<LookClip> | null {
  const usable = clips.filter((c) => fits(c, section, media));
  const sound = section === 'sound' ? usable.find((c) => c.track.kind === 'audio') : undefined;
  return usable.find((c) => c.clip.id === picked) ?? sound ?? usable[0] ?? null;
}
