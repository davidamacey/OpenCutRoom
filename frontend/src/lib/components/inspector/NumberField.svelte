<!-- One bounded number: a slider with its value beside it. It reports a value when the input is let go. -->
<script lang="ts">
  import { clamp, type NumberSpec } from '#lib/inspector/numbers.js';

  let {
    label,
    range,
    value,
    onchange,
    oninput,
    slider = true,
    disabled = false,
  }: {
    label: string;
    range: NumberSpec;
    value: number;
    onchange: (value: number) => void;
    /** Each value the slider passes through before it is let go. */
    oninput?: (value: number) => void;
    slider?: boolean;
    disabled?: boolean;
  } = $props();

  const id = $props.id();
  const shown = $derived(Math.round(value * 1000) / 1000);
  const fill = $derived(((clamp(shown, range) - range.min) / (range.max - range.min)) * 100);

  function commit(e: Event & { currentTarget: HTMLInputElement }) {
    const input = e.currentTarget;
    if (input.value === '') {
      input.value = String(shown);
      return;
    }
    const next = clamp(Number(input.value), range);
    input.value = String(next);
    if (next !== shown) onchange(next);
  }
</script>

<div class="flex flex-wrap items-center gap-x-2">
  <label class="label w-full" for={id}>{label}</label>
  {#if slider}
    <input
      type="range"
      class="range min-w-0 flex-1"
      aria-label="{label} slider"
      min={range.min}
      max={range.max}
      step={range.step}
      value={shown}
      style:--fill="{fill}%"
      {disabled}
      onchange={commit}
      oninput={oninput && ((e) => oninput(clamp(Number(e.currentTarget.value), range)))}
    />
  {/if}
  <input
    {id}
    type="number"
    class="input {slider ? 'w-20 shrink-0' : ''}"
    min={range.min}
    max={range.max}
    step={range.step}
    value={shown}
    {disabled}
    onchange={commit}
  />
</div>
