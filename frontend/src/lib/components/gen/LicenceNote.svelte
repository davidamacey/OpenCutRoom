<!-- The terms of a sound or of the model that makes it. -->
<script lang="ts">
  import type { SoundLicence } from '#lib/api/generated/types.gen.js';

  let { licence }: { licence: SoundLicence } = $props();
</script>

<p class="text-meta break-words {licence.home_use_only ? 'text-danger-text' : 'text-fg-2'}">
  Licence:
  {#if licence.url}
    <a class="underline" href={licence.url} target="_blank" rel="noreferrer">{licence.id}</a>
  {:else}
    {licence.id}
  {/if}
  {#if licence.home_use_only}
    (home use only: do not publish a video with this sound)
  {/if}
</p>
