<!-- Time labels; pressing or dragging on it moves the playhead. -->
<script lang="ts">
  import { clock, formatTimecode, snapToFrame } from '@scarlet/timeline';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import { rulerStep, ticks } from '#lib/timeline/view.js';

  let { controller }: { controller: TimelineController } = $props();

  const step = $derived(rulerStep(controller.pps));
  const marks = $derived(ticks(controller.visible.start, controller.visible.end, step));
  const session = $derived(controller.session);

  function seek(e: PointerEvent) {
    const left = (e.currentTarget as HTMLElement).getBoundingClientRect().left;
    const time = Math.max(0, (e.clientX - left) / controller.pps);
    session.seek(snapToFrame(Math.min(time, controller.duration), controller.fps));
  }
</script>

<div
  role="slider"
  tabindex="0"
  aria-label="Playhead"
  aria-valuemin={0}
  aria-valuemax={controller.duration}
  aria-valuenow={session.playhead}
  aria-valuetext={formatTimecode(session.playhead, controller.fps)}
  class="relative h-6 cursor-pointer touch-none border-b bg-surface-2 select-none"
  onpointerdown={(e) => {
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    seek(e);
  }}
  onpointermove={(e) => {
    if (e.buttons & 1) seek(e);
  }}
  onkeydown={(e) => {
    if (e.key === 'Home') session.seek(0);
    else if (e.key === 'End') session.seek(controller.duration);
    else return;
    e.preventDefault();
  }}
>
  {#each marks as mark (mark)}
    <span
      class="pointer-events-none absolute inset-y-0 border-l border-line-strong pl-1 font-mono text-caption text-fg-3"
      style:left="{mark * controller.pps}px"
    >
      {step < 1 ? formatTimecode(mark, controller.fps) : clock(mark)}
    </span>
  {/each}
</div>
