<!-- A colour and, where asked, its opacity, as the `#RRGGBB[AA]` the engine keeps. -->
<script lang="ts">
  import { splitColor, withAlpha } from '#lib/inspector/captions.js';
  import { RANGES } from '#lib/inspector/numbers.js';
  import NumberField from './NumberField.svelte';

  let {
    label,
    value,
    fallback,
    onchange,
    opacity = false,
  }: {
    label: string;
    value: string | undefined;
    fallback: string;
    onchange: (color: string) => void;
    opacity?: boolean;
  } = $props();

  const parts = $derived(splitColor(value, fallback));
</script>

<label>
  <span class="label">{label}</span>
  <input
    type="color"
    class="input h-10"
    value={parts.rgb}
    onchange={(e) => onchange(withAlpha(e.currentTarget.value, opacity ? parts.opacity || 1 : 1))}
  />
</label>
{#if opacity}
  <NumberField
    label="{label} opacity"
    range={RANGES.unit}
    value={parts.opacity}
    onchange={(v) => onchange(withAlpha(parts.rgb, v))}
  />
{/if}
