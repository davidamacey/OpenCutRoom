// The perf run's project, made through the engine's API: synthetic 480p files with a tone, picture and sound tracks
// of linked clips, markers, a few effects and keys. Small by default (40 files, 2+2 tracks, 2 minutes) so a shared,
// loaded host can run it; PERF_FILES, PERF_TRACKS and PERF_SECONDS make it bigger. The files are made once with a
// niced, two-thread ffmpeg into PERF_MEDIA_DIR and reused.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, type APIRequestContext } from '@playwright/test';
import type { MediaAsset } from '@scarlet/timeline';

const API = '/engine/api';
const FILES = Number(process.env.PERF_FILES ?? 40);
const FILE_SECONDS = 8;
/** Each track holds this many seconds of clips. */
const LENGTH = Number(process.env.PERF_SECONDS ?? 120);
const TRACKS = Number(process.env.PERF_TRACKS ?? 2);
const UPLOADS_AT_ONCE = 2;

/** Synthetic 480p clips with a tone, each a different hue. */
export function makeMedia(dir: string): string[] {
  mkdirSync(dir, { recursive: true });
  for (let n = 1; n <= FILES; n++) {
    const file = join(dir, `perf_${String(n).padStart(3, '0')}.mp4`);
    if (existsSync(file)) continue;
    // prettier-ignore
    execFileSync('nice', [
      '-n', '19', 'ffmpeg', '-threads', '2', '-loglevel', 'error', '-y',
      '-f', 'lavfi', '-i', `testsrc2=size=854x480:rate=30:duration=${FILE_SECONDS}`,
      '-f', 'lavfi', '-i', `sine=frequency=${200 + ((n * 37) % 800)}:duration=${FILE_SECONDS}`,
      '-vf', `hue=h=${(n * 1.8) % 360}`,
      '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '32', '-g', '30',
      '-c:a', 'aac', '-b:a', '48k', '-shortest', file,
    ]);
  }
  return readdirSync(dir)
    .filter((f) => /^perf_\d+\.mp4$/.test(f))
    .sort()
    .slice(0, FILES)
    .map((f) => join(dir, f));
}

async function ok<T>(response: Awaited<ReturnType<APIRequestContext['get']>>): Promise<T> {
  expect(response.ok(), `${response.url()}: ${response.status()}`).toBe(true);
  return (await response.json()) as T;
}

async function media(request: APIRequestContext, id: string): Promise<MediaAsset[]> {
  return (await ok<{ media: MediaAsset[] }>(await request.get(`${API}/projects/${id}/media`)))
    .media;
}

/** Upload the files a few at a time and wait until the engine has read them all. */
async function uploadAll(request: APIRequestContext, id: string, files: string[]): Promise<void> {
  const queue = [...files];
  const worker = async () => {
    for (let file = queue.shift(); file; file = queue.shift()) {
      await ok(
        await request.post(`${API}/projects/${id}/media`, {
          multipart: {
            file: {
              name: file.slice(file.lastIndexOf('/') + 1),
              mimeType: 'video/mp4',
              buffer: readFileSync(file),
            },
          },
          timeout: 120_000,
        })
      );
    }
  };
  await Promise.all(Array.from({ length: UPLOADS_AT_ONCE }, worker));
  await expect
    .poll(async () => (await media(request, id)).filter((m) => m.status === 'ready').length, {
      timeout: 15 * 60_000,
      intervals: [2000],
    })
    .toBe(files.length);
}

type Op = Record<string, unknown>;

/** The ops that lay out the tracks, clips, markers, effects and keys. */
function layout(assets: MediaAsset[]): Op[] {
  const ops: Op[] = [];
  const perTrack = Math.ceil(assets.length / TRACKS);
  const clipSeconds = LENGTH / perTrack;
  let asset = 0;
  for (let t = 0; t < TRACKS; t++) {
    const videoId = `perf-v${t + 1}`;
    const audioId = `perf-a${t + 1}`;
    ops.push({
      op: 'addTrack',
      track: { id: videoId, kind: 'video', name: `V${t + 2}`, clips: [] },
    });
    ops.push({
      op: 'addTrack',
      track: { id: audioId, kind: 'audio', name: `A${t + 2}`, clips: [] },
    });
    for (let n = 0; n < perTrack && asset < assets.length; n++, asset++) {
      const a = assets[asset];
      // Small gaps on the last track, so it has gaps to draw too.
      const at = n * clipSeconds + (t === TRACKS - 1 && n % 4 === 0 ? 0.5 : 0);
      const length = Math.min(clipSeconds - (t === TRACKS - 1 ? 0.5 : 0), FILE_SECONDS - 1);
      const link = `perf-link-${asset}`;
      const keyed = asset % 10 === 0;
      const base = { kind: 'media', mediaId: a.id, sourceIn: 0.5, sourceOut: 0.5 + length };
      ops.push({
        op: 'addClip',
        trackId: videoId,
        clip: {
          ...base,
          id: `perf-cv-${asset}`,
          timelineIn: at,
          link,
          volume: 0,
          ...(keyed && {
            opacityKeyframes: [
              { time: 0, opacity: 0 },
              { time: 1, opacity: 1 },
            ],
            effects: [
              {
                type: 'brightness',
                params: { value: 0 },
                keyframes: {
                  value: [
                    { time: 0.5, value: 0 },
                    { time: 2, value: 0.2 },
                  ],
                },
              },
            ],
          }),
        },
      });
      ops.push({
        op: 'addClip',
        trackId: audioId,
        clip: { ...base, id: `perf-ca-${asset}`, timelineIn: at, link },
      });
    }
  }
  for (let m = 0; m < LENGTH / 10; m++) {
    ops.push({
      op: 'addMarker',
      marker: { id: `perf-m-${m}`, time: m * 10 + 3, kind: 'note', text: `Marker ${m + 1}` },
    });
  }
  return ops;
}

interface Laid {
  tracks: {
    id: string;
    clips: { id: string; timelineIn: number; sourceIn?: number; sourceOut?: number }[];
  }[];
  markers: { id: string }[];
}

/** What a scenario's edit changes: the clips' places and spans, and the markers. */
function fingerprint(timeline: Laid): string {
  const clips = timeline.tracks
    .flatMap((t) =>
      t.clips.map((c) => [t.id, c.id, c.timelineIn, c.sourceIn, c.sourceOut].join(':'))
    )
    .sort();
  return [...clips, ...timeline.markers.map((m) => m.id).sort()].join('|');
}

/** The layout's own tracks and markers, as the ops add them. */
function laidOut(ops: Op[]): Laid {
  const tracks = new Map<string, Laid['tracks'][number]>();
  const markers: { id: string }[] = [];
  for (const op of ops) {
    if (op.op === 'addTrack') {
      const track = op.track as { id: string };
      tracks.set(track.id, { id: track.id, clips: [] });
    } else if (op.op === 'addClip') {
      tracks
        .get(op.trackId as string)
        ?.clips.push(op.clip as Laid['tracks'][number]['clips'][number]);
    } else if (op.op === 'addMarker') markers.push(op.marker as { id: string });
  }
  return { tracks: [...tracks.values()], markers };
}

/**
 * Put the timeline back to the layout: the perf tracks and markers are removed and laid out again whenever an earlier
 * edit (or an undo that went too far) left them otherwise. Every scenario starts from the same cut this way.
 */
export async function ensureLayout(
  request: APIRequestContext,
  projectId: string
): Promise<boolean> {
  // Reading the timeline stores the engine's first one (V1, A1), as the editor does.
  const { timeline } = await ok<{ timeline: Laid }>(
    await request.get(`${API}/projects/${projectId}/timeline`)
  );
  const assets = (await media(request, projectId)).sort((a, b) => a.name.localeCompare(b.name));
  const ops = layout(assets);
  const mine = {
    tracks: timeline.tracks.filter((t) => t.id.startsWith('perf-')),
    markers: timeline.markers.filter((m) => m.id.startsWith('perf-')),
  };
  if (fingerprint(mine) === fingerprint(laidOut(ops))) return false;
  const { project } = await ok<{ project: { head: string } }>(
    await request.get(`${API}/projects/${projectId}`)
  );
  const clear: Op[] = [
    ...mine.tracks.map((t) => ({ op: 'removeTrack', trackId: t.id })),
    ...mine.markers.map((m) => ({ op: 'removeMarker', markerId: m.id })),
  ];
  await ok(
    await request.post(`${API}/projects/${projectId}/changes?summary=true`, {
      data: {
        fromVersion: project.head,
        ops: [...clear, ...ops],
        description: 'Perf layout',
        autoApprove: true,
      },
      timeout: 120_000,
    })
  );
  return true;
}

/** Make the project and return its id. */
export async function buildHeavyProject(
  request: APIRequestContext,
  name: string,
  mediaDir: string
): Promise<string> {
  const files = makeMedia(mediaDir);
  const { project } = await ok<{ project: { id: string } }>(
    await request.post(`${API}/projects`, { data: { name } })
  );
  await uploadAll(request, project.id, files);
  await ensureLayout(request, project.id);
  return project.id;
}
