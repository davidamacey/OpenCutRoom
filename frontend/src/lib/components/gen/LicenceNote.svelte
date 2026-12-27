<!-- The terms of a model, of a voice's model or of a sound; without any, that its server does not state them. -->
<script lang="ts">
  import type { Licence, VoiceLicence } from '#lib/api/generated/types.gen.js';

  let { licence }: { licence: Licence | VoiceLicence | null | undefined } = $props();

  const limit = $derived.by(() => {
    if (!licence) return null;
    if ('home_use_only' in licence && licence.home_use_only)
      return 'home use only: read the licence before you publish or sell a video made with it';
    if ('non_commercial' in licence && licence.non_commercial)
      return 'non-commercial use only: do not use it in a video that is sold or earns money';
    return null;
  });
</script>

<p class="text-meta break-words {limit ? 'text-danger-text' : 'text-fg-2'}">
  {#if licence}
    Licence:
    {#if licence.url}
      <a class="underline" href={licence.url} target="_blank" rel="noreferrer">{licence.id}</a>
    {:else}
      {licence.id}
    {/if}
    {#if limit}({limit}){/if}
  {:else}
    Licence: not stated by its server
  {/if}
</p>
