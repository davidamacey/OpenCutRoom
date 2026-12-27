// Asking the engine to draw a graphic: POST /projects/{id}/graphics (Scarlet routes/graphics.ts), a multipart form of
// the render options and, unless a saved design is named, the page. A queued render answers with a job to wait for.
import {
  isGraphicRenderPending,
  type GraphicRenderRequest,
  type GraphicRenderResponse,
  type ScarletClient,
} from '@scarlet/shared';
import type { MediaAsset } from '@scarlet/timeline';

export interface DrawRequest {
  options: GraphicRenderRequest;
  html?: string;
}

export type Drawn = GraphicRenderResponse & { media?: MediaAsset };
export type GraphicEngine = Pick<ScarletClient, 'startGraphicRender' | 'waitGraphicRender'>;

/** How long each request waits for the drawing, and how many are made before giving up (10 minutes). */
const WAIT_SECONDS = 30;
const WAITS = 20;

export function graphicForm({ options, html }: DrawRequest): FormData {
  const form = new FormData();
  form.append('options', JSON.stringify(options));
  if (html !== undefined) form.append('html', html);
  return form;
}

/** Draw, waiting while it is queued. Null when `signal` calls the wait off. */
export async function drawGraphic(
  engine: GraphicEngine,
  projectId: string,
  request: DrawRequest,
  preview: boolean,
  signal: AbortSignal
): Promise<Drawn | null> {
  let answer = await engine.startGraphicRender(
    projectId,
    graphicForm(request),
    WAIT_SECONDS,
    preview
  );
  for (let waits = 0; isGraphicRenderPending(answer); waits++) {
    if (signal.aborted) return null;
    if (waits >= WAITS) {
      throw new Error('The title is taking too long to draw. It may still appear in Media.');
    }
    answer = await engine.waitGraphicRender(projectId, answer.jobId, WAIT_SECONDS);
  }
  return signal.aborted ? null : (answer as Drawn);
}
