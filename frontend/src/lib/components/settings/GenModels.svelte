<!-- The generation models cutroom reports; what cannot run is greyed with its reason. -->
<script lang="ts">
  import { errorText, settingsApi, type GenModel } from './api.js';

  let models = $state<GenModel[]>([]);
  let error = $state('');
  let loading = $state(true);

  settingsApi
    .genModels()
    .then((items) => (models = items))
    .catch((err: unknown) => (error = errorText(err)))
    .finally(() => (loading = false));
</script>

<div>
  <p class="label">Models</p>
  {#if loading}
    <p class="text-meta text-fg-3">Loading</p>
  {:else if error}
    <p class="text-meta break-words text-fg-3">{error}</p>
  {:else if !models.length}
    <p class="text-meta text-fg-3">No image or video models.</p>
  {:else}
    <ul class="flex flex-col gap-1">
      {#each models as model (model.id)}
        <li class="text-meta break-words {model.available === false ? 'text-fg-3' : 'text-fg-1'}">
          {model.name || model.id}
          <span class="text-fg-3">
            {[model.kind, model.available === false ? model.reason || 'unavailable' : model.state]
              .filter(Boolean)
              .join(', ')}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</div>
