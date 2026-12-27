<!--
  The player's sound: live peak and RMS per side, and the finished mix's loudness when asked for. Off by default on a
  touch screen: an iPhone's silent switch mutes sound routed through Web Audio, but not a media element's own.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { errorMessage } from '#lib/api/http.js';
  import { mixLoudness, type Loudness } from '#lib/player/loudness.js';
  import { dbfs, Meter } from '#lib/player/meters.js';

  let { media }: { media: HTMLMediaElement | undefined } = $props();

  const SAVED = 'opencutroom:meters';
  const FLOOR_DB = -60;
  /** How long the highest peak stays readable. */
  const HOLD_MS = 1500;
  const SILENT = { peak: -Infinity, rms: -Infinity, held: -Infinity, since: 0 };
  const SIDES = ['Left', 'Right'];

  const session = editorSession();
  const supported = typeof AudioContext !== 'undefined';

  let on = $state(
    (localStorage.getItem(SAVED) ??
      (globalThis.matchMedia?.('(pointer: coarse)').matches ? 'off' : 'on')) === 'on'
  );
  let failed = $state(false);
  let sides = $state.raw([SILENT, SILENT]);
  let meter: Meter | null = null;
  let frame = 0;

  const peak = $derived(Math.max(...sides.map((s) => s.held)));
  const width = (db: number) => `${Math.max(0, Math.min(1, 1 - db / FLOOR_DB)) * 100}%`;
  const said = (db: number) => (db < FLOOR_DB ? 'silent' : `${db.toFixed(0)} dB`);

  function rest() {
    cancelAnimationFrame(frame);
    sides = [SILENT, SILENT];
  }

  function tick(now: number) {
    if (!meter || !media || media.paused) return rest();
    sides = meter.read().map((level, i) => {
      const last = sides[i];
      const at = dbfs(level.peak);
      const fresh = at >= last.held || now - last.since > HOLD_MS;
      return {
        peak: at,
        rms: dbfs(level.rms),
        held: fresh ? at : last.held,
        since: fresh ? now : last.since,
      };
    });
    frame = requestAnimationFrame(tick);
  }

  /** From a click or the element's `play` event, where the browser lets an audio context run. */
  async function listen(element: HTMLMediaElement) {
    meter?.wake();
    if (!on || !supported) return;
    try {
      const found = await Meter.for(element);
      // Turned off or taken down while the context woke.
      if (!found || !on || element !== media) return;
      meter = found;
      meter.listen();
      rest();
      if (!element.paused) frame = requestAnimationFrame(tick);
    } catch {
      failed = true;
    }
  }

  $effect(() => {
    const element = media;
    if (!element) return;
    const play = () => void listen(element);
    element.addEventListener('play', play);
    element.addEventListener('pause', rest);
    if (!untrack(() => element.paused)) play();
    return () => {
      element.removeEventListener('play', play);
      element.removeEventListener('pause', rest);
      rest();
      meter?.stop();
      meter = null;
    };
  });

  function toggle() {
    on = !on;
    localStorage.setItem(SAVED, on ? 'on' : 'off');
    if (!on) {
      meter?.stop();
      rest();
    } else if (media) void listen(media);
  }

  let measuring = $state(false);
  let measured = $state.raw<(Loudness & { version: string }) | null>(null);
  let problem = $state<string | null>(null);
  const leaving = new AbortController();
  onDestroy(() => leaving.abort());

  async function measure() {
    const version = session.timeline?.version;
    if (!version) return;
    measuring = true;
    problem = null;
    try {
      const found = await mixLoudness(session.projectId, version, undefined, leaving.signal);
      measured = { ...found, version };
    } catch (e) {
      problem = errorMessage(e);
    } finally {
      measuring = false;
    }
  }
</script>

<div
  role="group"
  aria-label="Sound level"
  class="flex flex-wrap items-center gap-2 border-b border-line px-2 py-1 text-caption text-fg-2"
>
  {#if supported && !failed}
    <button type="button" class="btn-sm btn-ghost" aria-pressed={on} onclick={toggle}>
      Meters
    </button>
    {#if on}
      <div class="flex w-32 min-w-0 flex-col gap-0.5 sm:w-56">
        {#each sides as side, i (i)}
          <div
            role="meter"
            aria-label="{SIDES[i]} level"
            aria-valuemin={FLOOR_DB}
            aria-valuemax={0}
            aria-valuenow={Math.round(Math.max(FLOOR_DB, Math.min(0, side.peak)))}
            aria-valuetext={said(side.peak)}
            class="relative h-1.5 overflow-hidden rounded-chip bg-surface-3"
          >
            <div class="h-full bg-success" style:width={width(side.rms)}></div>
            {#if side.peak > FLOOR_DB}
              <div
                class={[
                  'absolute inset-y-0 w-0.5 -translate-x-full',
                  side.peak > -1 ? 'bg-danger' : side.peak > -6 ? 'bg-warn' : 'bg-fg-1',
                ]}
                style:left={width(side.peak)}
              ></div>
            {/if}
          </div>
        {/each}
      </div>
      <span class="w-14 font-mono tabular-nums" title="Highest peak in the last moment">
        {said(peak)}
      </span>
    {/if}
  {/if}
  <button
    type="button"
    class="btn-sm btn-ghost ml-auto"
    disabled={measuring || !session.timeline}
    onclick={measure}
  >
    {measuring ? 'Measuring' : 'Measure loudness'}
  </button>
  <span role="status">
    {#if problem}
      <span class="text-danger">{problem}</span>
    {:else if measured}
      <span class="font-mono tabular-nums">
        {measured.lufs === null ? 'No loudness to read' : `${measured.lufs.toFixed(1)} LUFS`}
      </span>
      {#if measured.version !== session.timeline?.version}(before the last edit){/if}
    {/if}
  </span>
</div>
