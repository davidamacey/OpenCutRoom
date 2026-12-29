// The platforms a film is set up for: one table of shape, size and loudness, and the steps that give a mix them.
import type { ScarletClient } from '@scarlet/shared';
import { findEffect } from '#lib/inspector/effects.js';
import { mixLoudnessOps } from '#lib/inspector/ops.js';
import { createMix, MAIN_MIX, openMix } from '#lib/mixes/mixes.js';
import { saveOps } from '#lib/timeline/save.js';

/**
 * The loudness every preset and the export page set, in LUFS: the usual figure for online video (the quick actions' "Online video").
 * None of the pages below publishes a loudness target.
 */
export const ONLINE_LUFS = -14;

export interface Platform {
  id: string;
  label: string;
  shape: '16:9' | '9:16';
  width: number;
  height: number;
  lufs: number;
  /** The platform's page the shape and size come from. */
  source: string;
}

const platform = (
  id: string,
  label: string,
  shape: Platform['shape'],
  source: string
): Platform => ({
  id,
  label,
  shape,
  // 1080p of the shape.
  ...(shape === '16:9' ? { width: 1920, height: 1080 } : { width: 1080, height: 1920 }),
  lufs: ONLINE_LUFS,
  source,
});

export const PLATFORMS: readonly Platform[] = [
  // Recommends 1920x1080 for 16:9.
  platform('youtube', 'YouTube', '16:9', 'https://support.google.com/youtube/answer/6375112'),
  // A square or vertical video of up to three minutes is a Short.
  platform('shorts', 'Shorts', '9:16', 'https://support.google.com/youtube/answer/15424877'),
  // 1.91:1 to 9:16, at least 720 pixels and 30 frames a second.
  platform('reels', 'Reels', '9:16', 'https://help.instagram.com/1038071743007909'),
  // The ad specification: 9:16, at least 540x960.
  platform(
    'tiktok',
    'TikTok',
    '9:16',
    'https://ads.tiktok.com/help/article/video-ads-specifications'
  ),
];

export const platformOf = (id: string): Platform => PLATFORMS.find((p) => p.id === id)!;

export type PlatformEngine = Pick<
  ScarletClient,
  'workspace' | 'branches' | 'switchBranch' | 'updateBranch' | 'proposeChangeSummary'
>;

/**
 * Opens a mix of the platform's shape (making one from the main cut when there is none) and gives it the platform's
 * size and loudness. Returns the mix's name. The loudness is saved as an edit made by hand, which Undo takes back.
 */
export async function setUpFor(
  engine: PlatformEngine,
  projectId: string,
  to: Platform
): Promise<string> {
  const [before, { branches }] = await Promise.all([
    engine.workspace(projectId),
    engine.branches(projectId),
  ]);
  const { project } = before;
  let name = project.branch ?? MAIN_MIX;
  if (project.settings.aspect !== to.shape) {
    const existing = branches.find((b) => b.settings?.aspect === to.shape);
    if (existing) {
      await openMix(engine, project, existing.name);
      name = existing.name;
    } else {
      name = await createMix(engine, project, branches, to.shape);
    }
  }
  const { project: opened, timeline } = await engine.workspace(projectId);
  const { width, height } = opened.settings;
  if (width !== to.width || height !== to.height) {
    await engine.updateBranch(projectId, name, {
      settings: { width: to.width, height: to.height },
    });
  }
  const loudness = findEffect(timeline?.audioEffects ?? [], 'loudnorm');
  if (timeline && loudness?.params.i !== to.lufs) {
    const saved = await saveOps(
      engine,
      projectId,
      timeline.version,
      mixLoudnessOps(timeline, to.lufs),
      `Set the video’s loudness for ${to.label}`
    );
    if (!saved.ok) throw new Error(saved.message);
  }
  return name;
}
