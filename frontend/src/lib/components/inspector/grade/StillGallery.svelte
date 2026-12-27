<!-- The stills kept to grade by: look at one beside the frame, or give its grade to the selected clips. -->
<script lang="ts">
  import { formatTimestamp } from '#lib/format.js';
  import type { Still } from '#lib/inspector/gradeStills.js';

  let {
    stills,
    reference,
    onapply,
    onremove,
    onreference,
  }: {
    stills: Still[];
    /** The still shown large beside the frame. */
    reference: string | null;
    onapply: (still: Still) => void;
    onremove: (still: Still) => void;
    onreference: (id: string | null) => void;
  } = $props();
</script>

{#if stills.length}
  <ul class="flex flex-col gap-2">
    {#each stills as still (still.id)}
      {const at = $derived(formatTimestamp(still.time))}
      <li class="flex flex-wrap items-center gap-2">
        <img
          src="data:image/jpeg;base64,{still.jpeg}"
          alt="Still at {at}"
          class="w-24 rounded-chip"
        />
        <span class="text-meta text-fg-2">{at}</span>
        <button
          type="button"
          class="btn-sm"
          aria-label="Apply the grade of the still at {at}"
          onclick={() => onapply(still)}
        >
          Apply
        </button>
        <button
          type="button"
          class="btn-sm"
          aria-label="Compare with the still at {at}"
          aria-pressed={reference === still.id}
          onclick={() => onreference(reference === still.id ? null : still.id)}
        >
          Compare
        </button>
        <button
          type="button"
          class="btn-sm"
          aria-label="Remove the still at {at}"
          onclick={() => onremove(still)}
        >
          Remove
        </button>
      </li>
    {/each}
  </ul>
{:else}
  <p class="text-meta text-fg-2">No stills yet. They stay in this browser.</p>
{/if}
