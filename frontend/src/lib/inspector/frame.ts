// Framing arithmetic for the picture controls.
import type { MediaAsset, ProjectSettings, Transform } from '@scarlet/timeline';

/**
 * The scale at which a picture covers the whole canvas: a transform's scale 1 fits the cropped source inside it.
 * Undefined while the source's size is unknown.
 */
export function fillScale(
  canvas: Pick<ProjectSettings, 'width' | 'height'> | undefined,
  asset: Pick<MediaAsset, 'width' | 'height'> | undefined,
  crop: Pick<Transform, 'cropLeft' | 'cropRight' | 'cropTop' | 'cropBottom'>
): number | undefined {
  if (!canvas || !asset?.width || !asset.height) return undefined;
  const width = asset.width * (1 - crop.cropLeft - crop.cropRight);
  const height = asset.height * (1 - crop.cropTop - crop.cropBottom);
  if (width <= 0 || height <= 0) return undefined;
  const across = canvas.width / width;
  const down = canvas.height / height;
  // A hair over, so rounding leaves no line of background.
  return Math.ceil((Math.max(across, down) / Math.min(across, down)) * 1000) / 1000;
}
