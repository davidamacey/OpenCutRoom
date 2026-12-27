// Final Cut's XML back in: reads an FCPXML file against a project's footage and offers the cut it describes as a
// change to review. The format is Apple's: see fcpxml/xml.ts for the reference.
import {
  exactRate,
  handoffFileNames,
  usedMedia,
  type MediaAsset,
  type Project,
  type Timeline,
} from '@scarlet/timeline';
import { engine } from '#lib/engine/client.js';
import { joinPictureAndSound, mergeInto } from './fcpxml/merge.js';
import { assetUrl, decoded, Walk } from './fcpxml/walk.js';
import { child, FcpxmlError, LeftOut, readFcpxml, timeOf } from './fcpxml/xml.js';

export { FcpxmlError } from './fcpxml/xml.js';

const last = (path: string) => path.slice(path.replaceAll('\\', '/').lastIndexOf('/') + 1);
const extension = (name: string) => /\.[^./\\]+$/.exec(name)?.[0] ?? '';
const key = (name: string) => name.normalize('NFC').toLowerCase();
const stem = (name: string) => key(name).replace(/\.[^.]+$/, '');

/** Finds the project's footage for an asset: by its path, its file's name, then the name without its extension. */
function footageFinder(project: Project, base: Timeline) {
  const index = (names: [string, MediaAsset][]) => {
    const found = new Map<string, MediaAsset>();
    for (const [name, asset] of names) if (!found.has(name)) found.set(name, asset);
    return found;
  };
  const { media } = project;
  // The handoff numbers copies that share a name, so its names are worked out again.
  const used = usedMedia(project, base);
  const copies = handoffFileNames(
    used.map((m) => (extension(m.name) ? m.name : `${m.name}${extension(m.path)}`))
  );
  const byPath = index(media.map((m) => [key(m.path), m]));
  const byName = index([
    ...copies.map((name, i): [string, MediaAsset] => [key(name), used[i]!]),
    ...media.map((m): [string, MediaAsset] => [key(m.name), m]),
    ...media.map((m): [string, MediaAsset] => [key(last(m.path)), m]),
  ]);
  const kindOf = (m: MediaAsset) => (m.kind === 'audio' ? 'sound' : 'picture');
  const byStem = index(media.map((m) => [`${kindOf(m)} ${stem(m.name)}`, m]));
  return (asset: Element): MediaAsset | undefined => {
    const path = decoded(assetUrl(asset)).replace(/^file:\/\/(localhost)?/, '');
    const file = last(path);
    const kind = asset.getAttribute('hasVideo') === '1' ? 'picture' : 'sound';
    return byPath.get(key(path)) ?? byName.get(key(file)) ?? byStem.get(`${kind} ${stem(file)}`);
  };
}

export interface FcpxmlCut {
  timeline: Timeline;
  /** What the file holds and the timeline can't, in words. */
  leftOut: string[];
}

/** The cut an FCPXML file describes, built from the project's current one, `base`. Throws `FcpxmlError`. */
export function readFcpxmlCut(text: string, project: Project, base: Timeline): FcpxmlCut {
  const root = readFcpxml(text);
  const projects = [...root.getElementsByTagName('project')];
  const sequence = projects[0] && child(projects[0], 'sequence');
  if (!sequence) {
    throw new FcpxmlError(
      'This file holds no project. In Final Cut, select the project and choose File, Export XML.'
    );
  }
  const left = new LeftOut();
  if (projects.length > 1) {
    left.add('Other projects in the file', `${projects.length - 1}`);
  }
  const resources = new Map(
    [...(child(root, 'resources')?.children ?? [])].map((el) => [el.getAttribute('id') ?? '', el])
  );
  const { rate } = exactRate(project.settings.fps);
  const fps = rate.num / rate.den;
  const format = resources.get(sequence.getAttribute('format') ?? '');
  const frameLength = format && timeOf(format, 'frameDuration');
  const sequenceFps = frameLength ? 1 / frameLength : fps;
  if (Math.abs(sequenceFps - fps) > 0.005) {
    const [from, to] = [sequenceFps, fps].map((n) => Number(n.toFixed(2)));
    left.add(`Its frame rate: cuts at ${from} fps moved to the nearest frame at ${to}`);
  }
  const missing = new Set<string>();
  const walk = new Walk({
    resources,
    media: footageFinder(project, base),
    frame: {
      width: Number(format?.getAttribute('width')) || project.settings.width,
      height: Number(format?.getAttribute('height')) || project.settings.height,
    },
    sequenceFps,
    fps,
    left,
    missing,
  });
  walk.sequence(sequence);
  if (missing.size) {
    throw new FcpxmlError('The file uses footage this project does not have.', [...missing]);
  }
  if (!walk.placed.length) throw new FcpxmlError('This project has no clips to import.');

  const media = new Map(project.media.map((m) => [m.id, m]));
  const names = {
    ofFile(mediaId: string, name: string) {
      const asset = media.get(mediaId);
      const own = asset ? [asset.name, last(asset.path)] : [];
      return !name || own.some((n) => stem(n) === stem(name) || stem(n) === key(name));
    },
  };
  const placed = joinPictureAndSound(walk.placed, 1 / fps);
  return {
    timeline: mergeInto(base, placed, walk.markers, names, fps),
    leftOut: left.lines(),
  };
}

const TIMEOUT_MS = 60_000;

/** Offers the file's cut as a change to review, and says what it left out. */
export async function importFcpxml(projectId: string, text: string): Promise<string[]> {
  const [{ timeline: base }, { project }] = await Promise.all([
    engine.timeline(projectId),
    engine.projectInfo(projectId),
  ]);
  const { timeline, leftOut } = readFcpxmlCut(text, project, base);
  // Never approved here: the editor sees it before it replaces the cut.
  await engine.request(
    'POST',
    `/projects/${encodeURIComponent(projectId)}/changes?summary=true`,
    { fromVersion: base.version, timeline, description: 'Timeline imported from Final Cut' },
    { signal: AbortSignal.timeout(TIMEOUT_MS) }
  );
  return leftOut;
}
