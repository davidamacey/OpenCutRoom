<script lang="ts">
  // Contract stub: the chat-transcript lane replaces this. Reads the session from context; no props.
  import { editorSession } from '#lib/editor/session.svelte.js';

  const session = editorSession();
</script>

<section aria-label="Transcript" class="h-full p-2 text-meta text-fg-3">
  Transcript of {session.sourceMediaId ?? 'the cut'}
</section>
