<!-- The bands of an equaliser: where each sits, how much it boosts or cuts, and how narrow it is. -->
<script lang="ts">
  import type { Effect } from '@scarlet/timeline';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { BAND_PARAMS, bandsChange, eqBands, type EqBand } from '#lib/inspector/effects.js';
  import NumberField from './NumberField.svelte';

  let {
    effect,
    onchange,
  }: { effect: Effect; onchange: (change: Record<string, unknown>) => void } = $props();

  const bands = $derived(eqBands(effect));
  const save = (next: EqBand[]) => onchange(bandsChange(next));
  const added = () =>
    Object.fromEntries(BAND_PARAMS.map((p) => [p.key, p.fallback])) as unknown as EqBand;
</script>

{#each bands as band, i (i)}
  <fieldset class="flex flex-col gap-2 rounded-control border border-line p-2">
    <legend class="px-1 text-meta text-fg-2">Band {i + 1}</legend>
    {#each BAND_PARAMS as param (param.key)}
      <NumberField
        label={param.label}
        range={param}
        slider={param.key === 'gain'}
        value={band[param.key]}
        onchange={(v) => save(bands.with(i, { ...band, [param.key]: v }))}
      />
    {/each}
    <button type="button" class="btn-sm self-start" onclick={() => save(bands.toSpliced(i, 1))}>
      <Icon name="trash-2" size={14} /> Remove band {i + 1}
    </button>
  </fieldset>
{/each}
<button type="button" class="btn-sm self-start" onclick={() => save([...bands, added()])}>
  <Icon name="plus" size={14} /> Add a band
</button>
