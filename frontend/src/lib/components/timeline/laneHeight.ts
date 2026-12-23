import type { TrackKind } from '@scarlet/timeline';

/** Shared by the lanes and their headers, which must line up. */
export const LANE_HEIGHT: Record<TrackKind, string> = {
  caption: 'h-8',
  video: 'h-14',
  audio: 'h-12',
};
