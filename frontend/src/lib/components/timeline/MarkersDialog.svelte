<!-- Add a marker at the playhead, and name, retype or remove the ones there are. -->
<script lang="ts">
  import { snapToFrame } from '@scarlet/timeline';
  import Modal from '#lib/components/Modal.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { formatTimestamp } from '#lib/format.js';
  import type { TimelineController } from '#lib/timeline/controller.svelte.js';
  import {
    addMarkerOps,
    MARKER_KINDS,
    removeMarkerOps,
    updateMarkerOps,
    type MarkerKind,
  } from '#lib/timeline/markers.js';

  let { controller, onclose }: { controller: TimelineController; onclose: () => void } = $props();

  let kind = $state<MarkerKind>('note');
  let text = $state('');
  const markers = $derived(controller.shown?.markers ?? []);

  async function add(e: SubmitEvent) {
    e.preventDefault();
    const at = snapToFrame(controller.session.playhead, controller.fps);
    if (await controller.commit(addMarkerOps(at, kind, text.trim()), 'Add a marker')) text = '';
  }
</script>

<Modal title="Markers" {onclose}>
  <form class="flex flex-wrap items-end gap-2" onsubmit={add}>
    <label class="w-32">
      <span class="label">Kind</span>
      <select class="select" bind:value={kind}>
        {#each MARKER_KINDS as option (option)}<option value={option}>{option}</option>{/each}
      </select>
    </label>
    <label class="min-w-0 flex-1">
      <span class="label">Text</span>
      <input class="input" bind:value={text} />
    </label>
    <button type="submit" class="btn btn-primary" disabled={controller.busy}>
      Add marker here
    </button>
  </form>
  <p class="mt-2 text-meta text-fg-2">Chapter markers become chapters in an exported file.</p>

  <ul class="mt-3 flex flex-col gap-2" aria-label="Markers">
    {#each markers as marker (marker.id)}
      {const at = $derived(formatTimestamp(marker.time))}
      <li class="flex items-center gap-2">
        <button
          type="button"
          class="btn-sm btn-ghost shrink-0 tabular-nums"
          aria-label="Go to {at}"
          onclick={() => controller.session.seek(marker.time)}
        >
          {at}
        </button>
        <select
          class="select w-28 shrink-0"
          aria-label="Kind of the marker at {at}"
          value={marker.kind}
          onchange={(e) =>
            void controller.commit(
              updateMarkerOps(marker.id, { kind: e.currentTarget.value as MarkerKind }),
              'Change a marker'
            )}
        >
          {#each MARKER_KINDS as option (option)}<option value={option}>{option}</option>{/each}
          {#if !MARKER_KINDS.includes(marker.kind)}
            <option value={marker.kind}>{marker.kind}</option>
          {/if}
        </select>
        <input
          class="input min-w-0 flex-1"
          aria-label="Text of the marker at {at}"
          value={marker.text}
          onchange={(e) =>
            void controller.commit(
              updateMarkerOps(marker.id, { text: e.currentTarget.value.trim() }),
              'Rename a marker'
            )}
        />
        <button
          type="button"
          class="btn-sm btn-ghost btn-icon"
          aria-label="Remove the marker at {at}"
          onclick={() => void controller.commit(removeMarkerOps(marker.id), 'Remove a marker')}
        >
          <Icon name="trash-2" size={14} />
        </button>
      </li>
    {:else}
      <li class="text-meta text-fg-3">No markers yet.</li>
    {/each}
  </ul>
</Modal>
