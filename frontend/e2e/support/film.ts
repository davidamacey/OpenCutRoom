// What the cut looks and sounds like when it leaves the editor: make the MP4 on the Export page, and read its frames
// and its sound back with the runner's FFmpeg.
import { spawnSync } from 'node:child_process';
import type { Locator, Page, TestInfo } from '@playwright/test';
import { panel } from './editor';
import type { Project } from './project';
import { expect } from './test';

/** A render of a few seconds, with room for a busy machine. */
export const RENDER_MS = 5 * 60_000;

/** The size frames are compared at. */
export const [WIDE, HIGH] = [160, 90];

/** Samples a second of `soundOf`. */
const RATE = 8000;

/** Press a download link and keep the file with the test's results. */
export async function download(link: Locator, testInfo: TestInfo): Promise<string> {
  const [file] = await Promise.all([link.page().waitForEvent('download'), link.click()]);
  const path = testInfo.outputPath(file.suggestedFilename());
  await file.saveAs(path);
  return path;
}

/** Make an MP4 on the Export page, of all of the cut or of the part between two seconds, and download it. */
export async function exportFilm(
  page: Page,
  project: Project,
  testInfo: TestInfo,
  part?: { from: number; to: number }
): Promise<string> {
  await page.goto(`${project.path}/export`);
  const section = page.getByRole('region', { name: 'Download a file' });
  if (part) {
    await section.getByText('Advanced').click();
    await section.getByLabel('From', { exact: true }).fill(String(part.from));
    await section.getByLabel('To', { exact: true }).fill(String(part.to));
  }
  await section.getByRole('button', { name: /^Make / }).click();
  await expect(section.getByText('Done', { exact: true })).toBeVisible({ timeout: RENDER_MS });
  return download(section.getByRole('link', { name: 'Download', exact: true }), testInfo);
}

function ffmpeg(args: string[], input?: Buffer): Buffer {
  const run = spawnSync('ffmpeg', ['-v', 'error', ...args], { input, maxBuffer: 1 << 28 });
  expect(run.status, String(run.error ?? run.stderr)).toBe(0);
  return run.stdout;
}

const SMALL = ['-frames:v', '1', '-pix_fmt', 'rgb24', '-vf'];
const SHRINK = `scale=${WIDE}:${HIGH}`;
const RAW = ['-f', 'rawvideo', '-'];

/** The frame of a video at a time, or a part of it, small, three bytes a pixel. */
export function frameAt(path: string, time: number, part = WHOLE): Buffer {
  const cut = `crop=iw*${part.width}:ih*${part.height}:iw*${part.x}:ih*${part.y}`;
  const frame = ffmpeg(['-ss', String(time), '-i', path, ...SMALL, `${cut},${SHRINK}`, ...RAW]);
  expect(frame.length, `a frame at ${time} s`).toBe(WIDE * HIGH * 3);
  return frame;
}

/** What the player shows now, as `frameAt` gives a film's frame: the picture without the bars around it. */
export async function shownFrame(page: Page): Promise<Buffer> {
  const box = await panel(page, 'Player').getByLabel('The cut', { exact: true }).boundingBox();
  if (!box) throw new Error('the programme monitor is not on screen');
  const width = Math.min(box.width, (box.height * WIDE) / HIGH);
  const height = (width * HIGH) / WIDE;
  const clip = {
    x: box.x + (box.width - width) / 2,
    y: box.y + (box.height - height) / 2,
    width,
    height,
  };
  return ffmpeg(
    ['-f', 'png_pipe', '-i', '-', ...SMALL, SHRINK, ...RAW],
    await page.screenshot({ clip })
  );
}

/** A part of the picture, 0 to 1 across and down. */
export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

const WHOLE: Area = { x: 0, y: 0, width: 1, height: 1 };

/** The mean of `value` over the pixels of an area, each given by where its three bytes start. */
function mean(area: Area, value: (at: number) => number): number {
  let [sum, pixels] = [0, 0];
  for (let y = Math.ceil(area.y * HIGH); y < Math.floor((area.y + area.height) * HIGH); y++)
    for (let x = Math.ceil(area.x * WIDE); x < Math.floor((area.x + area.width) * WIDE); x++) {
      sum += value((y * WIDE + x) * 3);
      pixels++;
    }
  return sum / pixels;
}

/** How much colour an area has: 0 is grey, 255 is pure colour everywhere. */
export const colourIn = (frame: Buffer, area = WHOLE): number =>
  mean(area, (at) => {
    const pixel = frame.subarray(at, at + 3);
    return Math.max(...pixel) - Math.min(...pixel);
  });

/** How bright an area is, 0 to 255. */
export const lightIn = (frame: Buffer, area = WHOLE): number =>
  mean(area, (at) => (frame[at]! + frame[at + 1]! + frame[at + 2]!) / 3);

/** How far two frames differ, 0 to 255 a channel. The same picture encoded twice is under 2. */
export const differenceIn = (a: Buffer, b: Buffer, area = WHOLE): number =>
  mean(
    area,
    (at) =>
      [0, 1, 2].reduce((sum, channel) => sum + Math.abs(a[at + channel]! - b[at + channel]!), 0) / 3
  );

/** A film's sound, both sides as one, -1 to 1. */
export function soundOf(path: string): Float32Array {
  const raw = ffmpeg(['-i', path, '-vn', '-ac', '1', '-ar', String(RATE), '-f', 'f32le', '-']);
  return new Float32Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length));
}

/** How loud a sound is between two seconds (root mean square). */
export function levelOf(sound: Float32Array, from = 0, to = sound.length / RATE): number {
  const part = sound.subarray(Math.round(from * RATE), Math.round(to * RATE));
  return Math.sqrt(part.reduce((sum, sample) => sum + sample * sample, 0) / part.length);
}

/** What is left of a sound when another is taken from it, as a part of its own level: 0 is the same sound. */
export function soundDifference(a: Float32Array, b: Float32Array): number {
  const length = Math.min(a.length, b.length);
  const left = a.subarray(0, length).map((sample, i) => sample - b[i]!);
  return levelOf(left) / levelOf(a);
}
