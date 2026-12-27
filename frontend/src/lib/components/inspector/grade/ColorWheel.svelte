<!--
  One wheel: a puck that pushes toward a hue, a level for all three channels, and each channel as a number. A grade
  made elsewhere shows as it is; nothing is written until the puck or a number is changed.
-->
<script lang="ts">
  import {
    setTriple,
    tripleToWheel,
    wheelToTriple,
    type Wheel,
    type WheelPosition,
  } from '#lib/inspector/grade.js';
  import NumberField from '../NumberField.svelte';
  import type { GradeControls } from './types.js';

  let { wheel, grade, edit, commit }: { wheel: Wheel } & GradeControls = $props();

  const CHANNELS = ['red', 'green', 'blue'];
  const STEPS: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, 1],
    ArrowDown: [0, -1],
  };

  const triple = $derived(grade[wheel.key] ?? [wheel.base, wheel.base, wheel.base]);
  const saved = $derived(tripleToWheel(triple, wheel));
  /** The puck while it is being moved. */
  let held = $state<WheelPosition | null>(null);
  const at = $derived(held ?? saved);

  const inDisc = (position: WheelPosition): WheelPosition => {
    const length = Math.hypot(position.x, position.y);
    return length <= 1 ? position : { ...position, x: position.x / length, y: position.y / length };
  };
  const shown = $derived(inDisc(at));

  const write = (position: WheelPosition) => {
    const next = wheelToTriple(position, wheel);
    return (g: GradeControls['grade']) => setTriple(g, wheel.key, next);
  };
  const save = (position: WheelPosition) => commit(write(position), `Grade: ${wheel.label}`);

  function move(position: WheelPosition) {
    held = inDisc(position);
    edit(write(held));
  }

  function release() {
    if (!held) return;
    const last = held;
    held = null;
    save(last);
  }

  function point(e: PointerEvent & { currentTarget: HTMLElement }) {
    const rect = e.currentTarget.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    move({
      x: ((e.clientX - rect.left) / rect.width) * 2 - 1,
      y: 1 - ((e.clientY - rect.top) / rect.height) * 2,
      master: at.master,
    });
  }

  function keydown(e: KeyboardEvent) {
    const step = STEPS[e.key];
    if (!step) return;
    e.preventDefault();
    const size = e.shiftKey ? 0.01 : 0.05;
    move({ x: shown.x + step[0] * size, y: shown.y + step[1] * size, master: at.master });
  }
</script>

<fieldset class="flex min-w-0 flex-col gap-2">
  <legend class="label">{wheel.label}</legend>
  <button
    type="button"
    class="wheel relative mx-auto aspect-square w-32 touch-none rounded-full border border-line-strong"
    aria-label="{wheel.label} wheel: red to the right. Arrow keys move it."
    onpointerdown={(e) => {
      e.currentTarget.setPointerCapture?.(e.pointerId);
      point(e);
    }}
    onpointermove={(e) => held && point(e)}
    onpointerup={release}
    onpointercancel={() => (held = null)}
    onkeydown={keydown}
    onkeyup={(e) => STEPS[e.key] && release()}
    onblur={release}
  >
    <span
      class="pointer-events-none absolute size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-fg-1 bg-surface-0"
      style:left="{50 + shown.x * 50}%"
      style:top="{50 - shown.y * 50}%"
    ></span>
  </button>
  <button
    type="button"
    class="btn-sm self-center"
    disabled={!grade[wheel.key]}
    onclick={() =>
      commit((g) => setTriple(g, wheel.key, [wheel.base, wheel.base, wheel.base]), 'Grade: centre')}
  >
    Centre the {wheel.label} wheel
  </button>
  <NumberField
    label="{wheel.label} level"
    range={wheel.range}
    value={wheel.base + saved.master}
    onchange={(v) => save({ ...saved, master: v - wheel.base })}
  />
  <div class="grid grid-cols-3 gap-1">
    {#each CHANNELS as channel, i (channel)}
      <NumberField
        label="{wheel.label} {channel}"
        range={wheel.range}
        slider={false}
        value={triple[i]!}
        onchange={(v) =>
          commit(
            (g) =>
              setTriple(
                g,
                wheel.key,
                triple.map((old, j) => (j === i ? v : old))
              ),
            `Grade: ${wheel.label}`
          )}
      />
    {/each}
  </div>
</fieldset>

<style>
  /* Hue angle 0 at the right, counter clockwise, as the puck's position reads. */
  .wheel {
    background:
      radial-gradient(circle, var(--color-surface-2) 0%, transparent 70%),
      conic-gradient(from 90deg, red, magenta, blue, cyan, lime, yellow, red);
  }
</style>
