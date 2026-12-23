// Stand-in for Scarlet's apps/web/src/lib/playbackLog.ts, which writes to Scarlet's desktop app log. Here the lines go
// to the browser console, only when the page is opened with `?playbacklog`.
type Fields = Record<string, unknown>;

const enabled = () =>
  typeof location !== 'undefined' && new URLSearchParams(location.search).has('playbacklog');
const ids = new WeakMap<object, string>();
let next = 0;

export function logId(target: object, prefix = 'e'): string {
  let id = ids.get(target);
  if (!id) ids.set(target, (id = `${prefix}${++next}`));
  return id;
}

export function playbackLog(event: string, fields?: Fields, _key?: string): void {
  if (enabled()) console.debug(`[playback] ${event}`, fields ?? {});
}

export const playbackLogging = (): boolean => enabled();

export function timeRanges(ranges: TimeRanges | undefined): [number, number][] {
  const out: [number, number][] = [];
  for (let i = 0; ranges && i < ranges.length; i++) out.push([ranges.start(i), ranges.end(i)]);
  return out;
}

export function mediaState(el: HTMLMediaElement): Fields {
  return {
    t: el.currentTime,
    paused: el.paused,
    ready: el.readyState,
    network: el.networkState,
    error: el.error?.code,
  };
}
