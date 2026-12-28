<!-- The AI mask of a clip's subject: ask for it, see it, use it. Empty until the feature is built. -->
<script lang="ts">
  import type { Inspector } from '#lib/inspector/inspector.svelte.js';
  import type { Placed } from '#lib/inspector/targets.js';

  const _props: { inspector: Inspector; placed: Placed } = $props();
</script>
