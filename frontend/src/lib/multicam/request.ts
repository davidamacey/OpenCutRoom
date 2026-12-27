import type { MediaAsset } from '@scarlet/timeline';

/**
 * The request that has the assistant line the cameras up. Measuring the offsets lives in Scarlet's
 * `timeline_sync_multicam`, so the panel asks for it in words; the switching stays with the editor.
 */
export function syncRequest(cameras: readonly MediaAsset[]): string {
  const list = cameras.map((m) => `- ${JSON.stringify(m.name)} (media id ${m.id})`);
  return [
    '/multi-cam Sync the cameras and do not switch between them: I cut in the camera viewer.',
    'Use timeline_sync_multicam with exactly these video recordings as the cameras:',
    ...list,
    'If the project has separate microphone recordings of the same moment, sync them too.',
  ].join('\n');
}
