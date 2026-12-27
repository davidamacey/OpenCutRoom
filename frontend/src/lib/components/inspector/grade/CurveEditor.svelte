<!--
  The curves. Press the plot to add a point and drag it; a point takes the arrow keys and Delete. The line drawn is
  Scarlet's own reading of the points.
-->
<script lang="ts">
  import { gradePixel } from '@scarlet/timeline';
  import Segmented from '#lib/components/ui/Segmented.svelte';
  import {
    addPoint,
    curvePoints,
    freePoint,
    MAX_POINTS,
    movePoint,
    removePoint,
    setCurve,
    type CurveChannel,
  } from '#lib/inspector/grade.js';
  import type { GradeControls } from './types.js';

  let { grade, edit, commit }: GradeControls = $props();

  const CHANNELS = [
    { value: 'rgb', label: 'All' },
    { value: 'red', label: 'Red' },
    { value: 'green', label: 'Green' },
    { value: 'blue', label: 'Blue' },
  ];
  const STEPS: Record<string, [number, number]> = {
    ArrowLeft: [-0.01, 0],
    ArrowRight: [0.01, 0],
    ArrowUp: [0, 0.01],
    ArrowDown: [0, -0.01],
  };

  let channel = $state<CurveChannel>('rgb');
  /** The points while one is being moved, and which. */
  let held = $state.raw<{ points: number[][]; index: number } | null>(null);
  const points = $derived(held?.points ?? curvePoints(grade, channel));

  const line = $derived(
    Array.from({ length: 101 }, (_, i) => {
      const x = i / 100;
      const [y] = gradePixel(points.length ? { curves: { rgb: points } } : {}, [x, x, x]);
      return `${i},${100 - y * 100}`;
    }).join(' ')
  );

  const save = (next: number[][]) => {
    const to = channel;
    commit((g) => setCurve(g, to, next), 'Grade: curve');
  };

  function move(index: number, x: number, y: number) {
    held = { index, points: movePoint(points, index, x, y) };
    const next = held.points;
    edit((g) => setCurve(g, channel, next));
  }

  function release() {
    if (!held) return;
    const next = held.points;
    held = null;
    save(next);
  }

  /** Where the pointer is on the plot, as input and output from 0 to 1. */
  function where(e: PointerEvent & { currentTarget: SVGElement }): [number, number] | null {
    const rect = e.currentTarget.getBoundingClientRect();
    if (!rect.width || !rect.height) return null;
    return [(e.clientX - rect.left) / rect.width, 1 - (e.clientY - rect.top) / rect.height];
  }

  function press(e: PointerEvent & { currentTarget: SVGElement }) {
    const at = where(e);
    if (!at) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    const picked = (e.target as Element).getAttribute('data-point');
    if (picked !== null) {
      held = { points, index: Number(picked) };
      return;
    }
    const next = addPoint(points, ...at);
    if (next === points) return;
    const index = next.findIndex((p) => !points.includes(p));
    held = { points: next, index };
    edit((g) => setCurve(g, channel, next));
  }

  function keydown(e: KeyboardEvent, index: number) {
    if (e.key === 'Delete' || e.key === 'Backspace') {
      e.preventDefault();
      save(removePoint(points, index));
      return;
    }
    const step = STEPS[e.key];
    if (!step) return;
    e.preventDefault();
    move(index, points[index]![0]! + step[0], points[index]![1]! + step[1]);
  }

  const percent = (v: number) => Math.round(v * 100);
</script>

<Segmented
  label="Curve"
  options={CHANNELS}
  value={channel}
  onchange={(value) => {
    held = null;
    channel = value as CurveChannel;
  }}
/>
<svg
  viewBox="-4 -4 108 108"
  class="aspect-square w-full max-w-64 touch-none self-center"
  role="application"
  aria-label="Curve plot: input across, output up"
>
  <!-- The inner box is the plot itself, so a press maps to input and output without the margin. -->
  <svg
    data-curve-plot
    x="0"
    y="0"
    width="100"
    height="100"
    viewBox="0 0 100 100"
    overflow="visible"
    role="presentation"
    onpointerdown={press}
    onpointermove={(e) => {
      const at = held && where(e);
      if (held && at) move(held.index, ...at);
    }}
    onpointerup={release}
    onpointercancel={() => (held = null)}
  >
    <rect width="100" height="100" class="fill-surface-2 stroke-line-strong" />
    <line x1="0" y1="100" x2="100" y2="0" class="stroke-line-strong" stroke-dasharray="2 2" />
    <polyline points={line} fill="none" class="stroke-accent" stroke-width="1.5" />
    {#each points as point, i (i)}
      <circle
        data-point={i}
        cx={point[0]! * 100}
        cy={100 - point[1]! * 100}
        r="3.5"
        class="cursor-grab fill-fg-1 stroke-surface-0"
        tabindex="0"
        role="button"
        aria-label="Point {i + 1}: input {percent(point[0]!)}%, output {percent(
          point[1]!
        )}%. Arrow keys move it, Delete removes it."
        onkeydown={(e) => keydown(e, i)}
        onkeyup={(e) => STEPS[e.key] && release()}
        onblur={release}
      />
    {/each}
  </svg>
</svg>
<div class="flex flex-wrap gap-2">
  <button
    type="button"
    class="btn-sm"
    disabled={points.length >= MAX_POINTS}
    onclick={() => save(addPoint(points, ...freePoint(points)))}
  >
    Add a point
  </button>
  <button type="button" class="btn-sm" disabled={!points.length} onclick={() => save([])}>
    Straighten
  </button>
</div>
