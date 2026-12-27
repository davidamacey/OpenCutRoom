<!-- Shown for a clip that plays a graphic: change its words and have it drawn again. -->
<script lang="ts">
  import { findClipLocation } from '@scarlet/timeline';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import TitleDialog from './TitleDialog.svelte';

  let { clipId }: { clipId: string } = $props();

  const session = editorSession();
  let open = $state(false);
  const graphic = $derived.by(() => {
    const clip = session.timeline && findClipLocation(session.timeline, clipId)?.clip;
    if (clip?.kind !== 'media') return false;
    return session.project?.media.find((m) => m.id === clip.mediaId)?.kind === 'graphic';
  });
</script>

{#if graphic}
  <button type="button" class="btn-sm self-start" onclick={() => (open = true)}>Edit title</button>
  {#if open}
    <TitleDialog {clipId} onclose={() => (open = false)} />
  {/if}
{/if}
