<!-- The versions a sound job made: listen, then add one to the cut as a change to review. -->
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import LicenceNote from './LicenceNote.svelte';
  import Icon from '#lib/components/ui/Icon.svelte';
  import { errorMessage } from '#lib/api/http.js';
  import type { SoundResult } from '#lib/api/generated/types.gen.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';
  import { formatTime } from '#lib/format.js';
  import { placeSound } from '#lib/gen/api.js';
  import { toast } from '#lib/stores/toast.svelte.js';

  let {
    result,
    measure = false,
    asked,
  }: {
    result: SoundResult;
    /** Read the tempo of each version at once, not only when asked. */
    measure?: boolean;
    /** The tempo that was asked for. */
    asked?: number | null;
  } = $props();

  const session = editorSession();
  const uid = $props.id();
  const music = $derived(result.sound === 'music');

  let at = $state(untrack(() => Math.round(session.playhead * 10) / 10));
  const sending = new SvelteSet<string>();
  const added = new SvelteSet<string>();
  const tempos = new SvelteMap<string, string>();

  async function readTempo(mediaId: string) {
    tempos.set(mediaId, 'Measuring the tempo');
    try {
      const { tempo } = await engine.musicBeats(session.projectId, mediaId);
      tempos.set(
        mediaId,
        'unclear' in tempo ? 'Tempo unclear' : `${Math.round(tempo.bpm)} BPM measured`
      );
    } catch {
      tempos.delete(mediaId);
    }
  }

  async function add(mediaId: string) {
    if (sending.has(mediaId) || added.has(mediaId)) return;
    sending.add(mediaId);
    try {
      await placeSound(session.projectId, {
        media_id: mediaId,
        sound: result.sound,
        at,
        branch: session.project?.branch,
      });
      added.add(mediaId);
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      sending.delete(mediaId);
    }
  }

  onMount(() => {
    if (measure && music) for (const item of result.items) void readTempo(item.media_id);
  });
</script>

<div class="flex min-w-0 flex-col gap-2">
  <p class="text-meta break-words text-fg-2">
    Model: {result.model}{asked ? `, asked for ${asked} BPM` : ''}
  </p>
  <LicenceNote licence={result.licence} />
  <ul class="flex flex-col gap-2">
    {#each result.items as item, i (item.media_id)}
      <li class="flex min-w-0 flex-col gap-1">
        <audio
          controls
          preload="none"
          class="w-full"
          aria-label="Version {i + 1}"
          src={engine.mediaFileUrl(item.media_id)}
        ></audio>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <span class="text-meta text-fg-3">
            {formatTime(item.seconds)}
            {tempos.get(item.media_id) ?? ''}
          </span>
          <div class="flex gap-2">
            {#if music && !tempos.has(item.media_id)}
              <button type="button" class="btn-sm" onclick={() => readTempo(item.media_id)}>
                Read tempo
              </button>
            {/if}
            {#if added.has(item.media_id)}
              <span class="chip chip-accent">Waits in Review</span>
            {:else if result.change_id && item.media_id === result.media_id}
              <span class="chip">Sent to Review</span>
            {:else if !result.clip_id}
              <button
                type="button"
                class="btn-sm"
                disabled={sending.has(item.media_id)}
                onclick={() => add(item.media_id)}
              >
                <Icon name="plus" size={14} /> Add to the cut
              </button>
            {/if}
          </div>
        </div>
      </li>
    {/each}
  </ul>
  {#if !result.clip_id}
    <div class="flex items-center gap-2">
      <label class="text-meta text-fg-2" for="{uid}-at">Add at (seconds)</label>
      <input id="{uid}-at" class="input w-28" type="number" min="0" step="0.1" bind:value={at} />
    </div>
  {/if}
</div>
