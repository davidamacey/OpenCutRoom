// A real editor session and timeline controller against an engine that keeps versions, for tests of both together.
import { applyOps, type Project, type Timeline, type TimelineOp } from '@scarlet/timeline';
import { vi, type Mock } from 'vitest';
import { EditorSession } from '#lib/editor/session.svelte.js';
import { TimelineController, type ControllerEngine } from '#lib/timeline/controller.svelte.js';
import { FPS, asset } from '#lib/timeline/testFixtures.js';

/** `workspace` is the test's mock of the engine client's read of a project. */
export async function openEditor(first: Timeline, workspace: Mock) {
  let [head, saves] = [first, 1];
  const propose = vi.fn(
    async (_: string, body: { fromVersion: string; ops: TimelineOp[]; description: string }) => {
      if (body.fromVersion !== head.version) throw new Error('made on an old version');
      head = { ...applyOps(head, body.ops), version: `v${++saves}` };
      return { change: { id: 'c', toVersion: head.version } };
    }
  );
  workspace.mockImplementation(async () => ({
    project: {
      id: 'p1',
      head: head.version,
      branch: 'main',
      settings: { fps: FPS, width: 1920, height: 1080, sampleRate: 48000 },
      media: [asset('m1', 100), asset('m2', 100)],
    } as unknown as Project,
    timeline: head,
  }));
  const session = new EditorSession('p1');
  await session.refresh();
  const engine = {
    proposeChangeSummary: propose,
    waveform: async () => ({ peaks: [] }),
    frameUrl: (mediaId: string, time: number) => `/frame/${mediaId}?t=${time}`,
  } as unknown as ControllerEngine;
  const controller = new TimelineController(session, engine);
  const sent = () =>
    propose.mock.calls.map(([, body]) => ({ from: body.fromVersion, ops: body.ops }));
  return { session, controller, sent, head: () => head, put: (next: Timeline) => (head = next) };
}
export type OpenEditor = Awaited<ReturnType<typeof openEditor>>;
