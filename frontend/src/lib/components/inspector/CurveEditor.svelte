<!--
  One key's curve: time across, value up. The line is the engine's own easing. Drag a handle, or focus it and press the
  arrow keys, to make a cubic bezier.
-->
<script lang="ts">
  import type { CubicBezier, KeyframeEase } from '@scarlet/timeline';
  import { bezierFrom, curveSamples, moveHandle } from '#lib/inspector/keys.js';
  import NumberField from './NumberField.svelte';

  let { ease, onchange }: { ease: KeyframeEase; onchange: (ease: CubicBezier) => void } = $props();

  const STEPS: Record<string, [number, number]> = {
    ArrowLeft: [-0.05, 0],
    ArrowRight: [0.05, 0],
    ArrowUp: [0, 0.05],
    ArrowDown: [0, -0.05],
  };
  /** The values the plot shows: room for a curve that overshoots. */
  const TOP = 1.5;
  const BOTTOM = -0.5;
  const px = (x: number) => x * 100;
  const py = (y: number) => (TOP - y) * 100;

  /** The handles while one is being moved, and which. */
  let held = $state.raw<{ bezier: CubicBezier; handle: 0 | 1 } | null>(null);
  const bezier = $derived(held?.bezier ?? bezierFrom(ease));
  const line = $derived(
    curveSamples(held?.bezier ?? ease)
      .map(([x, y]) => `${px(x)},${py(y)}`)
      .join(' ')
  );
  const handles = $derived([
    { handle: 0 as const, x: bezier[0], y: bezier[1], from: 0 },
    { handle: 1 as const, x: bezier[2], y: bezier[3], from: 1 },
  ]);

  function release() {
    if (!held) return;
    const next = held.bezier;
    held = null;
    onchange(next);
  }

  const move = (handle: 0 | 1, x: number, y: number) =>
    (held = { handle, bezier: moveHandle(bezier, handle, x, y) });

  function drag(e: PointerEvent & { currentTarget: SVGSVGElement }) {
    const rect = e.currentTarget.getBoundingClientRect();
    if (!held || !rect.width || !rect.height) return;
    move(
      held.handle,
      (e.clientX - rect.left) / rect.width,
      TOP - ((e.clientY - rect.top) / rect.height) * (TOP - BOTTOM)
    );
  }

  function keydown(e: KeyboardEvent, handle: 0 | 1) {
    const step = STEPS[e.key];
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    move(handle, bezier[handle * 2]! + step[0], bezier[handle * 2 + 1]! + step[1]);
  }

  const names = ['First handle', 'Second handle'];
  const fields = ['First handle, time', 'First handle, value', 'Second handle, time'];
</script>

<div class="flex w-full flex-col gap-2">
  <svg
    viewBox="0 0 100 200"
    class="h-48 w-24 touch-none self-center overflow-visible"
    role="application"
    aria-label="Curve: time across, value up"
    onpointermove={drag}
    onpointerup={release}
    onpointercancel={() => (held = null)}
  >
    <rect y={py(1)} width="100" height="100" class="fill-surface-2 stroke-line-strong" />
    <polyline points={line} fill="none" class="stroke-accent" stroke-width="2" />
    {#each handles as h (h.handle)}
      <line x1={px(h.from)} y1={py(h.from)} x2={px(h.x)} y2={py(h.y)} class="stroke-line-strong" />
      <circle
        data-handle={h.handle}
        cx={px(h.x)}
        cy={py(h.y)}
        r="6"
        class="cursor-grab fill-fg-1 stroke-surface-0"
        tabindex="0"
        role="button"
        aria-label="{names[h.handle]}: time {h.x}, value {h.y}. Arrow keys move it."
        onpointerdown={(e) => {
          e.currentTarget.ownerSVGElement?.setPointerCapture?.(e.pointerId);
          held = { handle: h.handle, bezier };
        }}
        onkeydown={(e) => keydown(e, h.handle)}
        onkeyup={(e) => STEPS[e.key] && release()}
        onblur={release}
      />
    {/each}
  </svg>
  <div class="grid grid-cols-2 gap-2">
    {#each [...fields, 'Second handle, value'] as label, i (label)}
      <NumberField
        {label}
        range={{ min: i % 2 ? -2 : 0, max: i % 2 ? 3 : 1, step: 0.01, fallback: 0 }}
        slider={false}
        value={bezier[i]!}
        onchange={(v) => {
          const handle = i < 2 ? 0 : 1;
          const next = [bezier[handle * 2]!, bezier[handle * 2 + 1]!];
          next[i % 2] = v;
          onchange(moveHandle(bezier, handle, next[0]!, next[1]!));
        }}
      />
    {/each}
  </div>
</div>
