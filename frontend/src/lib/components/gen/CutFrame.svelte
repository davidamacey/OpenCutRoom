<!-- The picture of the cut at one moment, from the engine. -->
<script lang="ts">
  import { frameAt } from '#lib/gen/form.js';
  import { editorSession } from '#lib/editor/session.svelte.js';
  import { engine } from '#lib/engine/client.js';
  import { formatTimestamp } from '#lib/format.js';

  let { time, label }: { time: number; label: string } = $props();

  const session = editorSession();
  const src = $derived.by(() => {
    const version = session.timeline?.version;
    const fps = session.project?.settings.fps;
    if (!version || !fps) return null;
    const path = `/projects/${encodeURIComponent(session.projectId)}/versions/${version}/frame`;
    return `${engine.url(path)}?frame=${frameAt(time, fps)}&view=monitor`;
  });
</script>

<figure class="min-w-0 flex-1">
  {#if src}
    <img {src} alt="{label} at {formatTimestamp(time)}" class="w-full rounded-control bg-black" />
  {/if}
  <figcaption class="mt-1 text-meta text-fg-2">{label} ({formatTimestamp(time)})</figcaption>
</figure>
