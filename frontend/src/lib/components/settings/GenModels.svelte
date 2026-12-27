<!-- The generation models cutroom reports; what cannot run is greyed with its reason. -->
<script lang="ts">
  import LicenceNote from '#lib/components/gen/LicenceNote.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import { genModels } from '#lib/gen/api.js';
  import type { ModelsResponse } from '#lib/gen/types.js';

  let answer = $state<ModelsResponse | null>(null);
  let error = $state('');

  genModels()
    .then((found) => (answer = found))
    .catch((err: unknown) => (error = errorMessage(err)));
</script>

<div>
  <p class="label">Models</p>
  {#if error}
    <p class="text-meta break-words text-fg-3">{error}</p>
  {:else if !answer}
    <p class="text-meta text-fg-3">Loading</p>
  {:else if answer.reason}
    <p class="text-meta break-words text-fg-3">{answer.reason}</p>
  {:else if !answer.items.length}
    <p class="text-meta text-fg-3">No image, video or sound models.</p>
  {:else}
    <ul class="flex flex-col gap-1">
      {#each answer.items as model (model.id)}
        <li class="text-meta break-words {model.available === false ? 'text-fg-3' : 'text-fg-1'}">
          {model.name || model.id}
          <span class="text-fg-3">
            {[model.kind, model.available === false ? model.reason || 'unavailable' : model.state]
              .filter(Boolean)
              .join(', ')}
          </span>
          <LicenceNote licence={model.licence} />
        </li>
      {/each}
    </ul>
  {/if}
</div>
