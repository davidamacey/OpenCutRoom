<script lang="ts">
  // Contract stub: the timeline lane replaces this. Reads the session from context; no props.
  import { editorSession } from '#lib/editor/session.svelte.js';

  const session = editorSession();
</script>

<section aria-label="Timeline" class="h-full p-2 text-meta text-fg-3">
  Timeline ({session.timeline?.tracks.length ?? 0} tracks)
</section>
