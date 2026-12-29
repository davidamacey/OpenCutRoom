// A project on the stack under test, read and prepared through the engine's API as the page's own session, so a
// test can check what an edit saved and not only what the screen shows.
import { readFileSync } from 'node:fs';
import { expect, type APIResponse, type Page } from '@playwright/test';
import type { MediaAsset, MediaClip, Timeline, Track } from '@scarlet/timeline';
import { fixture } from './env';

const API = '/engine/api';

const MIME: Record<string, string> = {
  '.mp4': 'video/mp4',
  '.png': 'image/png',
  '.m4a': 'audio/mp4',
};

async function json<T>(response: APIResponse): Promise<T> {
  await expect(response).toBeOK();
  return (await response.json()) as T;
}

export class Project {
  private constructor(
    private readonly page: Page,
    readonly id: string,
    readonly name: string
  ) {}

  static async create(page: Page, name: string): Promise<Project> {
    const { project } = await json<{ project: { id: string } }>(
      await page.request.post(`${API}/projects`, { data: { name } })
    );
    return new Project(page, project.id, name);
  }

  /** The project the editor is showing, for one made through the page. */
  static current(page: Page, name: string): Project {
    const id = new URL(page.url()).pathname.split('/')[2];
    return new Project(page, id, name);
  }

  get path(): string {
    return `/p/${this.id}`;
  }

  async timeline(): Promise<Timeline> {
    const body = await json<{ timeline: Timeline }>(
      await this.page.request.get(`${API}/projects/${this.id}/timeline`)
    );
    return body.timeline;
  }

  /** Edit the timeline behind the page's back: what a test starts from. */
  async change(ops: object[], description = 'Set up'): Promise<void> {
    const { version: fromVersion } = await this.timeline();
    const data = { fromVersion, ops, description, autoApprove: true };
    await json(
      await this.page.request.post(`${API}/projects/${this.id}/changes?summary=true`, { data })
    );
  }

  async track(name: string): Promise<Track> {
    const track = (await this.timeline()).tracks.find((t) => t.name === name);
    if (!track) throw new Error(`the timeline has no track ${name}`);
    return track;
  }

  /** The media clips of a track, in the order they play. */
  async clips(trackName: string): Promise<MediaClip[]> {
    return (await this.track(trackName)).clips
      .filter((clip): clip is MediaClip => clip.kind === 'media')
      .sort((a, b) => a.timelineIn - b.timelineIn);
  }

  /** The nth clip of a track, which must be there. */
  async clip(trackName: string, index = 0): Promise<MediaClip> {
    const clip = (await this.clips(trackName))[index];
    if (!clip) throw new Error(`${trackName} has no clip ${index}`);
    return clip;
  }

  async media(): Promise<MediaAsset[]> {
    const body = await json<{ media: MediaAsset[] }>(
      await this.page.request.get(`${API}/projects/${this.id}/media`)
    );
    return body.media;
  }

  /** Wait until every file of the project has been read, and there are `count` of them. */
  async waitForMedia(count: number, timeout = 90_000): Promise<void> {
    await expect
      .poll(async () => (await this.media()).map((m) => m.status ?? 'ready'), { timeout })
      .toEqual(Array(count).fill('ready'));
  }

  async upload(name: string): Promise<void> {
    const before = (await this.media()).length;
    await json(
      await this.page.request.post(`${API}/projects/${this.id}/media`, {
        multipart: {
          file: {
            name,
            mimeType: MIME[name.slice(name.lastIndexOf('.'))] ?? 'application/octet-stream',
            buffer: readFileSync(fixture(name)),
          },
        },
      })
    );
    await this.waitForMedia(before + 1);
  }

  /** To the engine's Trash. The page is left first, so it does not ask for a project that has gone. */
  async remove(): Promise<void> {
    // Leaving while an edit is still being saved would cut its request off.
    await expect(this.page.locator('[aria-label="Timeline"][aria-busy="true"]')).toHaveCount(0);
    await this.page.goto('about:blank');
    await expect(await this.page.request.delete(`${API}/projects/${this.id}`)).toBeOK();
  }
}

/** A name no other project of the run has. */
export const projectName = (): string => `E2E ${Date.now().toString(36)}`;
