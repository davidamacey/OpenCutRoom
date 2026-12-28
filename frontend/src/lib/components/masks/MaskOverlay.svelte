<!--
  Lies over the programme's picture: takes the clicks and the box that say what to mask, and tints what was found.
  Empty until the feature is built. `covered` is true while another monitor lies over the programme.
-->
<script lang="ts">
  import type { PlayerController } from '#lib/player/controller.svelte.js';

  const _props: { player: PlayerController; covered: boolean } = $props();
</script>
